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
    ]));
    assert_eq!(
        share(&source, state(&source), &target, before, &probe),
        Err(Kept::Changed)
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"written meanwhile");
    assert_eq!(files.names(), ["one", "two"]);

    let again = files.write("three", &content(1));
    let probe = Meanwhile(Mutex::new(vec![Box::new(write) as Step, Box::new(write)]));
    assert_eq!(
        share(&source, state(&source), &again, state(&again), &probe),
        Err(Kept::Changed)
    );
    assert_eq!(std::fs::read(&again).unwrap(), b"written meanwhile");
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
