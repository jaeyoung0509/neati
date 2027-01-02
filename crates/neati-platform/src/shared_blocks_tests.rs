use super::*;
use crate::open_files::FixedOpenFileProbe;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Mutex;

const MIB: usize = 1024 * 1024;
const IDLE: FixedOpenFileProbe = FixedOpenFileProbe(OpenFileState::Idle);

struct Files {
    folder: tempfile::TempDir,
}

impl Files {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().unwrap(),
        }
    }

    fn write(&self, name: &str, content: &[u8]) -> PathBuf {
        let path = self.folder.path().join(name);
        std::fs::write(&path, content).unwrap();
        // A file is only placed on the disk once it is written out.
        File::open(&path).unwrap().sync_all().unwrap();
        path
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

fn content(seed: u8) -> Vec<u8> {
    (0..3 * MIB + 17)
        .map(|at| (at % 251) as u8 ^ seed)
        .collect()
}

fn state(path: &Path) -> FileState {
    sharable(&std::fs::symlink_metadata(path).unwrap()).unwrap()
}

fn placed(path: &Path) -> [i64; 3] {
    let file = open(path).unwrap();
    let bytes = file.metadata().unwrap().len();
    placement(&file, bytes).unwrap()
}

fn tag(path: &Path, name: &str, value: &[u8]) {
    let name = CString::new(name).unwrap();
    let path = CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: both strings end with a zero byte and `value` has its length.
    let done = unsafe {
        libc::setxattr(
            path.as_ptr(),
            name.as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
            0,
        )
    };
    assert_eq!(done, 0);
}

#[test]
fn two_copies_share_their_blocks_and_everything_else_stays() {
    let files = Files::new();
    let source = files.write("one", &content(1));
    let target = files.write("two", &content(1));
    tag(&source, "com.example.only-source", b"x");
    tag(&target, "com.example.tag", b"blue");
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o640)).unwrap();
    let old_time = std::time::UNIX_EPOCH + std::time::Duration::new(1_600_000_000, 123_456_789);
    File::options()
        .write(true)
        .open(&target)
        .unwrap()
        .set_modified(old_time)
        .unwrap();
    let before = std::fs::metadata(&target).unwrap();
    let tags = attributes(&open(&target).unwrap());
    assert_ne!(placed(&source), placed(&target));

    share(&source, state(&source), &target, state(&target), &IDLE).unwrap();

    assert_eq!(placed(&source), placed(&target), "the same blocks");
    assert_eq!(std::fs::read(&target).unwrap(), content(1));
    let after = std::fs::metadata(&target).unwrap();
    assert_eq!(after.modified().unwrap(), old_time);
    assert_eq!(after.created().unwrap(), before.created().unwrap());
    assert_eq!(after.mode(), before.mode());
    assert_eq!(attributes(&open(&target).unwrap()), tags);
    assert_eq!(files.names(), ["one", "two"], "nothing is left behind");

    // They are two files again as soon as one of them changes.
    std::fs::write(&target, b"new").unwrap();
    assert_eq!(std::fs::read(&source).unwrap(), content(1));
}

#[test]
fn a_file_that_is_not_what_it_was_stays() {
    let files = Files::new();
    let source = files.write("one", &content(1));
    let target = files.write("two", &content(1));
    let (was_source, was_target) = (state(&source), state(&target));

    let mut other = content(1);
    *other.last_mut().unwrap() ^= 1;
    let changed = files.write("three", &other);
    assert_eq!(
        share(&source, was_source, &changed, state(&changed), &IDLE),
        Err(Kept::Different),
        "one byte at the very end"
    );
    assert_eq!(std::fs::read(&changed).unwrap(), other);

    std::fs::write(&target, content(2)).unwrap();
    assert_eq!(
        share(&source, was_source, &target, was_target, &IDLE),
        Err(Kept::Changed)
    );
    assert_eq!(std::fs::read(&target).unwrap(), content(2));

    std::fs::write(&source, content(3)).unwrap();
    assert_eq!(
        share(&source, was_source, &target, state(&target), &IDLE),
        Err(Kept::Changed)
    );
    assert_eq!(files.names(), ["one", "three", "two"]);
}

#[test]
fn links_and_special_files_are_refused() {
    let files = Files::new();
    let source = files.write("one", &content(1));
    let target = files.write("two", &content(1));
    let known = state(&target);
    let link = files.folder.path().join("link");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert_eq!(
        share(&source, state(&source), &link, known, &IDLE),
        Err(Kept::Changed)
    );
    std::fs::hard_link(&target, files.folder.path().join("second-name")).unwrap();
    assert!(sharable(&std::fs::metadata(&target).unwrap()).is_none());
    assert_eq!(
        share(&source, state(&source), &target, known, &IDLE),
        Err(Kept::Special)
    );
    assert!(sharable(&std::fs::metadata(files.folder.path()).unwrap()).is_none());
}

/// Says the file is idle, and lets a test act at that moment.
struct Meanwhile<F>(Mutex<Vec<F>>);

impl<F> std::fmt::Debug for Meanwhile<F> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Meanwhile")
    }
}

impl<F: Fn(&Path) -> OpenFileState + Send> OpenFileProbe for Meanwhile<F> {
    fn observe(&self, path: &Path) -> OpenFileState {
        let mut steps = self.0.lock().unwrap();
        assert!(!steps.is_empty(), "looked more often than expected");
        steps.remove(0)(path)
    }
}

type Step = Box<dyn Fn(&Path) -> OpenFileState + Send>;

#[test]
fn a_file_in_use_stays_before_and_after_the_swap() {
    let files = Files::new();
    let source = files.write("one", &content(1));
    let target = files.write("two", &content(1));
    let before = state(&target);
    for unsafe_state in [OpenFileState::InUse, OpenFileState::Unknown] {
        let probe = FixedOpenFileProbe(unsafe_state);
        assert_eq!(
            share(&source, state(&source), &target, before, &probe),
            Err(Kept::Open)
        );
        let late = Meanwhile(Mutex::new(vec![
            Box::new(|_: &Path| OpenFileState::Idle) as Step,
            Box::new(move |_: &Path| unsafe_state),
            Box::new(|_: &Path| OpenFileState::Idle),
        ]));
        assert_eq!(
            share(&source, state(&source), &target, before, &late),
            Err(Kept::Open)
        );
        assert_eq!(state(&target), before, "the very same file is back");
        assert_eq!(files.names(), ["one", "two"]);
    }
}

#[test]
fn what_somebody_writes_during_the_swap_is_never_lost() {
    let files = Files::new();
    let source = files.write("one", &content(1));
    let target = files.write("two", &content(1));
    let before = state(&target);
    let write = |path: &Path| {
        std::fs::write(path, b"written meanwhile").unwrap();
        OpenFileState::Idle
    };
    let probe = Meanwhile(Mutex::new(vec![
        Box::new(|_: &Path| OpenFileState::Idle) as Step,
        Box::new(write),
        Box::new(|_: &Path| OpenFileState::Idle),
    ]));
    assert_eq!(
        share(&source, state(&source), &target, before, &probe),
        Err(Kept::Changed)
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"written meanwhile");
    assert_eq!(files.names(), ["one", "two"]);

    // Written and closed while the first look was still going on.
    let again = files.write("three", &content(1));
    let probe = Meanwhile(Mutex::new(vec![Box::new(write) as Step]));
    assert_eq!(
        share(&source, state(&source), &again, state(&again), &probe),
        Err(Kept::Changed)
    );
    assert_eq!(std::fs::read(&again).unwrap(), b"written meanwhile");
    assert_eq!(files.names(), ["one", "three", "two"]);
}

/// How a program saves a file.
#[derive(Debug, Clone, Copy)]
enum Save {
    Over,
    InPlace,
}

impl Save {
    fn to(self, path: &Path) {
        match self {
            Self::InPlace => std::fs::write(path, b"a new save").unwrap(),
            Self::Over => {
                let fresh = path.with_file_name("saving");
                std::fs::write(&fresh, b"a new save").unwrap();
                std::fs::rename(&fresh, path).unwrap();
            }
        }
    }
}

#[test]
fn a_save_under_the_files_name_stays_when_the_swap_is_undone() {
    for save in [Save::Over, Save::InPlace] {
        for verdict in [OpenFileState::Unknown, OpenFileState::InUse] {
            let files = Files::new();
            let source = files.write("one", &content(1));
            let target = files.write("film.mov", &content(1));
            let saved = target.clone();
            // The old file is looked at under its other name just then.
            let probe = Meanwhile(Mutex::new(vec![
                Box::new(|_: &Path| OpenFileState::Idle) as Step,
                Box::new(move |_: &Path| {
                    save.to(&saved);
                    verdict
                }),
            ]));
            let other = target.with_file_name("film (kept by neati).mov");
            assert_eq!(
                share(&source, state(&source), &target, state(&target), &probe),
                Err(Kept::Beside(other.clone())),
                "{save:?} {verdict:?}"
            );
            assert_eq!(std::fs::read(&target).unwrap(), b"a new save");
            assert_eq!(std::fs::read(&other).unwrap(), content(1));
            assert_eq!(
                files.names(),
                ["film (kept by neati).mov", "film.mov", "one"]
            );
        }
    }
}

#[test]
fn a_save_at_the_moment_of_the_way_back_has_the_files_name() {
    for seen in [OpenFileState::Idle, OpenFileState::InUse] {
        let files = Files::new();
        let source = files.write("one", &content(1));
        let target = files.write("two", &content(1));
        // The third look is at the clone, after it gave the name back. The
        // program opened it before and writes now.
        let probe = Meanwhile(Mutex::new(vec![
            Box::new(|_: &Path| OpenFileState::Idle) as Step,
            Box::new(|_: &Path| OpenFileState::InUse),
            Box::new(move |clone: &Path| {
                Save::InPlace.to(clone);
                seen
            }),
        ]));
        let other = target.with_file_name("two (kept by neati)");
        assert_eq!(
            share(&source, state(&source), &target, state(&target), &probe),
            Err(Kept::Beside(other.clone()))
        );
        assert_eq!(std::fs::read(&target).unwrap(), b"a new save");
        assert_eq!(std::fs::read(&other).unwrap(), content(1));
    }
}

#[test]
fn a_clone_that_may_be_open_stays_beside_the_old_file() {
    let files = Files::new();
    let source = files.write("one", &content(1));
    let target = files.write("two", &content(1));
    files.write("two (kept by neati)", b"from another time");
    let before = state(&target);
    let probe = Meanwhile(Mutex::new(vec![
        Box::new(|_: &Path| OpenFileState::Idle) as Step,
        Box::new(|_: &Path| OpenFileState::Unknown),
        Box::new(|_: &Path| OpenFileState::Unknown),
    ]));
    let other = target.with_file_name("two (kept by neati 2)");
    assert_eq!(
        share(&source, state(&source), &target, before, &probe),
        Err(Kept::Beside(other.clone()))
    );
    assert_eq!(state(&target), before, "the very same file is back");
    assert_eq!(std::fs::read(&other).unwrap(), content(1));
    let earlier = files.folder.path().join("two (kept by neati)");
    assert_eq!(std::fs::read(earlier).unwrap(), b"from another time");
}

#[test]
fn a_file_that_went_away_meanwhile_is_kept_beside() {
    let files = Files::new();
    let source = files.write("one", &content(1));
    let target = files.write("two", &content(1));
    let gone = target.clone();
    let probe = Meanwhile(Mutex::new(vec![
        Box::new(|_: &Path| OpenFileState::Idle) as Step,
        Box::new(move |_: &Path| {
            std::fs::remove_file(&gone).unwrap();
            OpenFileState::InUse
        }),
    ]));
    let other = target.with_file_name("two (kept by neati)");
    assert_eq!(
        share(&source, state(&source), &target, state(&target), &probe),
        Err(Kept::Beside(other.clone()))
    );
    assert_eq!(std::fs::read(&other).unwrap(), content(1));
    assert_eq!(files.names(), ["one", "two (kept by neati)"]);
}

#[test]
fn a_check_that_breaks_off_removes_nothing() {
    let files = Files::new();
    let source = files.write("one", &content(1));
    let target = files.write("two", &content(1));
    let probe = Meanwhile(Mutex::new(vec![
        Box::new(|_: &Path| OpenFileState::Idle) as Step,
        Box::new(|old: &Path| {
            std::fs::write(old, b"written meanwhile").unwrap();
            panic!("the check broke off")
        }),
    ]));
    let (source_state, target_state) = (state(&source), state(&target));
    let broke = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        share(&source, source_state, &target, target_state, &probe)
    }));
    assert!(broke.is_err());
    let kept: Vec<Vec<u8>> = files
        .names()
        .iter()
        .map(|name| std::fs::read(files.folder.path().join(name)).unwrap())
        .collect();
    assert_eq!(kept.len(), 3, "the old file is still there");
    assert!(kept.contains(&b"written meanwhile".to_vec()));
}

#[test]
fn the_real_open_file_check_does_not_mistake_neati_for_another_program() {
    let files = Files::new();
    let source = files.write("one", &content(1));
    let target = files.write("two", &content(1));
    let probe = crate::open_files::NativeOpenFileProbe;
    share(&source, state(&source), &target, state(&target), &probe).unwrap();
    assert_eq!(placed(&source), placed(&target));

    let third = files.write("three", &content(1));
    let _held = File::open(&third).unwrap();
    assert_eq!(
        share(&source, state(&source), &third, state(&third), &probe),
        Err(Kept::Open)
    );
}
