use super::*;
use neati_platform::open_files::FixedOpenFileProbe;
use std::os::unix::fs::{symlink, PermissionsExt};
use ClaudeVersionUse::{Current, Free, Newest, Running, Unknown};

const IDLE: FixedOpenFileProbe = FixedOpenFileProbe(OpenFileState::Idle);

fn home(versions: &[&str], current: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join(".local/share/claude/versions");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(home.path().join(".local/bin")).unwrap();
    for version in versions {
        add(home.path(), version);
    }
    symlink(folder.join(current), home.path().join(".local/bin/claude")).unwrap();
    home
}

fn add(home: &Path, version: &str) {
    let path = home.join(".local/share/claude/versions").join(version);
    std::fs::write(&path, version).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn uses(home: &Path, probe: &dyn OpenFileProbe) -> Vec<(String, ClaudeVersionUse)> {
    installed(home, probe)
        .into_iter()
        .map(|one| (one.version, one.used_by))
        .collect()
}

fn all_unknown_below_the_newest(home: &Path) -> bool {
    uses(home, &IDLE)
        .iter()
        .all(|(_, used)| matches!(used, Current | Newest | Unknown))
}

#[test]
fn only_an_older_version_nothing_uses_is_free() {
    // 2.1.99 is older than 2.1.346, whatever the letters say.
    let home = home(&["2.0.37", "2.1.99", "2.1.346", "2.1.400"], "2.1.346");
    assert_eq!(
        uses(home.path(), &IDLE),
        [
            ("2.1.400".to_string(), Newest),
            ("2.1.346".to_string(), Current),
            ("2.1.99".to_string(), Free),
            ("2.0.37".to_string(), Free),
        ]
    );
}

#[test]
fn an_open_or_unclear_version_stays() {
    let home = home(&["1.0.0", "2.0.0"], "2.0.0");
    let old = |state| uses(home.path(), &FixedOpenFileProbe(state))[1].1;
    assert_eq!(old(OpenFileState::InUse), Running);
    assert_eq!(old(OpenFileState::Unknown), Unknown);
    assert_eq!(old(OpenFileState::Idle), Free);
}

#[test]
fn a_command_that_leads_elsewhere_keeps_everything() {
    let home = home(&["1.0.0", "2.0.0"], "2.0.0");
    let command = home.path().join(".local/bin/claude");
    for target in [
        home.path().join("other/claude"),
        home.path().join(".local/share/claude/versions/9.9.9"),
    ] {
        std::fs::remove_file(&command).unwrap();
        symlink(target, &command).unwrap();
        assert!(all_unknown_below_the_newest(home.path()));
    }
    std::fs::remove_file(&command).unwrap();
    assert!(all_unknown_below_the_newest(home.path()), "no command");
    std::fs::write(&command, "#!/bin/sh").unwrap();
    assert!(all_unknown_below_the_newest(home.path()), "a script");
}

#[test]
fn a_relative_command_link_is_followed_from_its_own_folder() {
    let home = home(&["1.0.0", "2.0.0"], "2.0.0");
    let command = home.path().join(".local/bin/claude");
    std::fs::remove_file(&command).unwrap();
    symlink("../share/claude/versions/2.0.0", &command).unwrap();
    assert_eq!(uses(home.path(), &IDLE)[1].1, Free);
}

#[test]
fn anything_unexpected_in_the_folder_keeps_everything() {
    let folder = |home: &tempfile::TempDir| home.path().join(".local/share/claude/versions");
    let fresh = || home(&["1.0.0", "2.0.0"], "2.0.0");

    let named = fresh();
    add(named.path(), "2.1.0-beta");
    assert!(all_unknown_below_the_newest(named.path()));

    let nested = fresh();
    std::fs::create_dir(folder(&nested).join("1.5.0")).unwrap();
    assert!(all_unknown_below_the_newest(nested.path()));

    let linked = fresh();
    symlink("1.0.0", folder(&linked).join("1.5.0")).unwrap();
    assert!(all_unknown_below_the_newest(linked.path()));

    let shared = fresh();
    std::fs::hard_link(folder(&shared).join("1.0.0"), shared.path().join("kept")).unwrap();
    assert!(all_unknown_below_the_newest(shared.path()));

    let finder = fresh();
    std::fs::write(folder(&finder).join(".DS_Store"), "x").unwrap();
    assert_eq!(uses(finder.path(), &IDLE)[1].1, Free);
}

#[test]
fn a_linked_folder_is_not_the_installers() {
    let real = home(&["1.0.0", "2.0.0"], "2.0.0");
    let other = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(other.path().join(".local/share")).unwrap();
    symlink(
        real.path().join(".local/share/claude"),
        other.path().join(".local/share/claude"),
    )
    .unwrap();
    assert!(installed(other.path(), &IDLE).is_empty());
    assert!(installed(tempfile::tempdir().unwrap().path(), &IDLE).is_empty());
}

#[test]
fn only_a_plain_release_number_is_a_version() {
    assert_eq!(number("2.1.346"), Some([2, 1, 346]));
    for name in [
        "2.1",
        "2.1.3.4",
        "2.1.x",
        "v2.1.3",
        "2.01.3",
        "2..3",
        "",
        "2.1.99999999999",
    ] {
        assert_eq!(number(name), None, "{name}");
    }
}
