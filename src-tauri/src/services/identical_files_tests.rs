use super::*;
use crate::models::NeatiSettings;
use neati_platform::open_files::{FixedOpenFileProbe, OpenFileState};
use neati_platform::path_algebra::PathFlavor;

const SIZE: usize = 1024 * 1024 + 5;

fn write(path: &Path, seed: u8) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, vec![seed; SIZE]).unwrap();
    std::fs::File::open(path).unwrap().sync_all().unwrap();
}

fn service(home: &Path, open_files: OpenFileState) -> IdenticalFiles {
    IdenticalFiles::new(
        Arc::new(
            PlatformEnvironment::simulated(PathFlavor::Posix).with_home(home.to_str().unwrap()),
        ),
        Arc::new(SettingsAuthority::new(NeatiSettings {
            project_folders: vec!["~/code".into()],
            ..NeatiSettings::default()
        })),
        Arc::new(FixedOpenFileProbe(open_files)),
        StorageOperationGate::default(),
        Arc::new(ExecutionBudgets::new()),
    )
}

fn look(service: &IdenticalFiles, home: &Path) -> IdenticalReport {
    service
        .look(&Search::default(), &[home.join("code")])
        .unwrap()
}

#[test]
fn a_group_shares_one_copy_and_is_not_found_again() {
    let home = tempfile::tempdir().unwrap();
    for name in ["a/model", "b/model", "c/model"] {
        write(&home.path().join("code").join(name), 1);
    }
    let real_home = home.path().canonicalize().unwrap();
    assert!(service(&real_home, OpenFileState::Idle)
        .roots()
        .contains(&real_home.join("code")));
    let service = service(home.path(), OpenFileState::Idle);

    let report = look(&service, home.path());
    let group = &report.groups[0];
    assert_eq!((report.files, group.saves), (3, 2 * SIZE as u64));
    assert_eq!(group.copies[0].folder, "~/code/a");

    let outcome = service.share(&group.id).unwrap();
    assert_eq!((outcome.shared, outcome.saved), (2, 2 * SIZE as u64));
    assert!(outcome.kept.is_empty());
    for name in ["a/model", "b/model", "c/model"] {
        let content = std::fs::read(home.path().join("code").join(name)).unwrap();
        assert_eq!(content, vec![1; SIZE]);
    }
    assert_eq!(service.share(&group.id).unwrap_err(), OLD_LIST, "once");
    assert!(look(&service, home.path()).groups.is_empty());
}

#[test]
fn what_stays_is_named_with_its_reason_and_saves_nothing() {
    let home = tempfile::tempdir().unwrap();
    write(&home.path().join("code/a/model"), 1);
    write(&home.path().join("code/b/model"), 1);
    let busy = service(home.path(), OpenFileState::Unknown);
    let report = look(&busy, home.path());
    let outcome = busy.share(&report.groups[0].id).unwrap();
    assert_eq!((outcome.shared, outcome.saved), (0, 0));
    assert_eq!(outcome.kept[0].reason, KeptReason::Open);
    assert_eq!(outcome.kept[0].copy.folder, "~/code/b");

    let service = service(home.path(), OpenFileState::Idle);
    let report = look(&service, home.path());
    write(&home.path().join("code/b/model"), 2);
    let outcome = service.share(&report.groups[0].id).unwrap();
    assert_eq!(outcome.kept[0].reason, KeptReason::Changed);
    assert!(service.share("../../etc/passwd").is_err());
}

#[test]
fn another_copy_stands_in_when_the_first_one_changed() {
    let home = tempfile::tempdir().unwrap();
    let code = home.path().join("code");
    write(&code.join("a/model"), 1);
    write(&code.join("z/model"), 1);
    let cloned = std::process::Command::new("/bin/cp")
        .arg("-c")
        .args([code.join("a/model"), code.join("a/model 2")])
        .status()
        .unwrap();
    assert!(cloned.success());
    let service = service(home.path(), OpenFileState::Idle);
    let report = look(&service, home.path());
    write(&code.join("a/model"), 9);

    let outcome = service.share(&report.groups[0].id).unwrap();
    assert_eq!((outcome.shared, outcome.saved), (1, SIZE as u64));
    assert_eq!(std::fs::read(code.join("a/model")).unwrap(), vec![9; SIZE]);
}

#[test]
fn a_stopped_search_keeps_the_last_list() {
    let home = tempfile::tempdir().unwrap();
    write(&home.path().join("code/a"), 1);
    write(&home.path().join("code/b"), 1);
    let service = service(home.path(), OpenFileState::Idle);
    let report = look(&service, home.path());
    let search = Search::default();
    search.cancelled.store(true, Ordering::Relaxed);
    assert_eq!(service.look(&search, &[]).unwrap_err(), STOPPED);
    assert_eq!(service.share(&report.groups[0].id).unwrap().shared, 1);
}

#[test]
fn a_saved_folder_the_app_would_refuse_is_never_read() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().canonicalize().unwrap();
    for folder in ["code", ".ssh", "real"] {
        std::fs::create_dir(home.join(folder)).unwrap();
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(home.join("real"), home.join("linked")).unwrap();
    let mut service = service(&home, OpenFileState::Idle);
    service.settings = Arc::new(SettingsAuthority::new(NeatiSettings {
        project_folders: ["~/code", "~/.ssh", "~/linked", "~/gone", "/"]
            .map(String::from)
            .to_vec(),
        ..NeatiSettings::default()
    }));
    let roots = service.roots();
    assert!(roots.contains(&home.join("code")));
    for refused in [".ssh", "linked", "gone"] {
        assert!(!roots.contains(&home.join(refused)), "{refused}");
    }
    assert!(!roots.contains(&PathBuf::from("/")));
}
