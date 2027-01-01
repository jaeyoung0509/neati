use super::*;
use neati_platform::open_files::OpenFileState;
use neati_platform::path_algebra::PathFlavor;
use neati_platform::NativeRemovalBackend;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};

/// Answers in order, then repeats the last one.
#[derive(Debug)]
struct Probe(Mutex<Vec<OpenFileState>>);

impl OpenFileProbe for Probe {
    fn observe(&self, _path: &Path) -> OpenFileState {
        let mut answers = self.0.lock().unwrap();
        if answers.len() > 1 {
            answers.remove(0)
        } else {
            answers[0]
        }
    }
}

struct Fixture {
    home: tempfile::TempDir,
    service: ClaudeVersions,
}

impl Fixture {
    fn new(answers: Vec<OpenFileState>) -> Self {
        let home = tempfile::tempdir().unwrap();
        // The native backend refuses a linked parent, and /var is one.
        let root = std::fs::canonicalize(home.path()).unwrap();
        std::fs::create_dir_all(root.join(".local/share/claude/versions")).unwrap();
        std::fs::create_dir_all(root.join(".local/bin")).unwrap();
        let environment =
            PlatformEnvironment::simulated(PathFlavor::Posix).with_home(root.to_str().unwrap());
        let fixture = Self {
            service: ClaudeVersions::new(
                Arc::new(environment),
                Arc::new(Probe(Mutex::new(answers))),
                Arc::new(NativeRemovalBackend),
                StorageOperationGate::default(),
            ),
            home,
        };
        fixture.add("1.0.0");
        fixture.add("2.0.0");
        fixture.use_version("2.0.0");
        fixture
    }

    fn path(&self, version: &str) -> PathBuf {
        self.home
            .path()
            .join(".local/share/claude/versions")
            .join(version)
    }

    fn add(&self, version: &str) {
        std::fs::write(self.path(version), version).unwrap();
        std::fs::set_permissions(self.path(version), std::fs::Permissions::from_mode(0o755))
            .unwrap();
    }

    fn use_version(&self, version: &str) {
        let command = self.home.path().join(".local/bin/claude");
        let _ = std::fs::remove_file(&command);
        symlink(self.path(version), command).unwrap();
    }

    fn id(&self, version: &str) -> String {
        self.service
            .list()
            .into_iter()
            .find(|one| one.version == version)
            .expect("listed")
            .id
    }
}

#[test]
fn a_free_version_goes_and_the_others_stay() {
    let fixture = Fixture::new(vec![OpenFileState::Idle]);
    let id = fixture.id("1.0.0");
    fixture.service.remove(&id).unwrap();
    assert!(!fixture.path("1.0.0").exists());
    assert!(fixture.path("2.0.0").exists());
    assert_eq!(fixture.service.remove(&id).unwrap_err(), OLD_LIST);
}

#[test]
fn the_version_in_use_is_refused_even_by_its_id() {
    let fixture = Fixture::new(vec![OpenFileState::Idle]);
    let refused = fixture.service.remove(&fixture.id("2.0.0")).unwrap_err();
    assert!(refused.contains("in use"), "{refused}");
    assert!(fixture.path("2.0.0").exists());
    assert_eq!(fixture.service.remove("2.0.0").unwrap_err(), OLD_LIST);
}

#[test]
fn a_session_that_starts_during_the_inspection_keeps_it() {
    // Free in the list and in the first check, open right before removal.
    let fixture = Fixture::new(vec![
        OpenFileState::Idle,
        OpenFileState::Idle,
        OpenFileState::InUse,
    ]);
    let refused = fixture.service.remove(&fixture.id("1.0.0")).unwrap_err();
    assert!(refused.contains("in use now"), "{refused}");
    assert!(fixture.path("1.0.0").exists());
}

#[test]
fn a_changed_link_or_file_keeps_it() {
    let fixture = Fixture::new(vec![OpenFileState::Idle]);
    let id = fixture.id("1.0.0");
    fixture.use_version("1.0.0");
    assert!(fixture.service.remove(&id).is_err());

    fixture.use_version("2.0.0");
    let id = fixture.id("1.0.0");
    std::fs::remove_file(fixture.path("1.0.0")).unwrap();
    std::fs::write(fixture.path("other"), "keeps the old inode busy").unwrap();
    fixture.add("1.0.0");
    std::fs::write(fixture.path("1.0.0"), "another program").unwrap();
    std::fs::remove_file(fixture.path("other")).unwrap();
    assert_eq!(fixture.service.remove(&id).unwrap_err(), OLD_LIST);
    assert!(fixture.path("1.0.0").exists());
}

/// The rule rests on the native check seeing a running program.
#[cfg(target_os = "macos")]
#[test]
fn a_running_version_is_seen_by_the_native_check() {
    let fixture = Fixture::new(vec![OpenFileState::Idle]);
    std::fs::copy("/bin/sleep", fixture.path("1.0.0")).unwrap();
    let mut running = std::process::Command::new(fixture.path("1.0.0"))
        .arg("30")
        .spawn()
        .unwrap();
    let seen = neati_platform::open_files::observe_open_files(&fixture.path("1.0.0"));
    running.kill().unwrap();
    running.wait().unwrap();
    assert_eq!(seen, OpenFileState::InUse);
}
