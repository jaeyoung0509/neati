use super::*;
use std::fs::{File, FileTimes};
use std::time::Duration;

const DAY: u64 = 24 * 60 * 60;

/// Sets a path's access and modification time to `days_ago` days before now.
fn age(path: &Path, days_ago: u64) {
    let when = std::time::SystemTime::now() - Duration::from_secs(days_ago * DAY);
    let file = File::open(path).expect("open for times");
    file.set_times(FileTimes::new().set_accessed(when).set_modified(when))
        .expect("set times");
}

/// A build unit whose fingerprint was last read `days_ago` days ago.
fn build_unit(target: &Path, profile: &str, package: &str, hash: &str, days_ago: u64) -> PathBuf {
    let unit = target.join(profile).join("build").join(package).join(hash);
    fs::create_dir_all(unit.join("fingerprint")).unwrap();
    fs::create_dir_all(unit.join("out")).unwrap();
    fs::write(unit.join("out/lib.rlib"), vec![7u8; 8192]).unwrap();
    let hash_file = unit.join("fingerprint/lib-package");
    fs::write(&hash_file, b"0123456789abcdef").unwrap();
    for path in [
        hash_file.clone(),
        unit.join("out/lib.rlib"),
        unit.join("fingerprint"),
        unit.join("out"),
        unit.clone(),
    ] {
        age(&path, days_ago);
    }
    unit
}

fn incremental_unit(target: &Path, profile: &str, name: &str, days_ago: u64) -> PathBuf {
    let unit = target.join(profile).join("incremental").join(name);
    let session = unit.join("s-abc-def");
    fs::create_dir_all(&session).unwrap();
    fs::write(session.join("query-cache.bin"), vec![1u8; 4096]).unwrap();
    for path in [session.join("query-cache.bin"), session, unit.clone()] {
        age(&path, days_ago);
    }
    unit
}

fn relatives(found: &StaleUnits) -> Vec<String> {
    let mut names: Vec<String> = found
        .units
        .iter()
        .map(|unit| unit.relative.to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn recognizes_only_the_per_unit_layout_shapes() {
    let ok = |path: &str| unit_kind(Path::new(path));
    assert_eq!(
        ok("debug/build/serde/0123456789abcdef"),
        Some(UnitKind::Build)
    );
    assert_eq!(
        ok("aarch64-apple-darwin/release/build/serde/0123456789abcdef"),
        Some(UnitKind::Build)
    );
    assert_eq!(
        ok("debug/incremental/serde-1abc"),
        Some(UnitKind::Incremental)
    );
    // A legacy `<package>-<hash>` build folder, the profile itself, a parent
    // escape, a hidden profile and an absolute path are not units.
    assert_eq!(ok("debug/build/serde-0123456789abcdef"), None);
    assert_eq!(ok("debug/build/serde/not-a-hash"), None);
    assert_eq!(ok("debug"), None);
    assert_eq!(ok("../debug/build/serde/0123456789abcdef"), None);
    assert_eq!(ok(".hidden/build/serde/0123456789abcdef"), None);
    assert_eq!(ok("/debug/build/serde/0123456789abcdef"), None);
    assert_eq!(ok("a/b/c/build/serde/0123456789abcdef"), None);
}

#[test]
fn finds_units_that_trail_the_newest_use_and_keeps_the_rest() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("target");
    build_unit(&target, "debug", "app", "aaaaaaaaaaaaaaaa", 0);
    build_unit(&target, "debug", "app", "bbbbbbbbbbbbbbbb", 10);
    build_unit(&target, "debug", "serde", "cccccccccccccccc", 1);
    incremental_unit(&target, "debug", "app-new", 0);
    incremental_unit(&target, "debug", "app-old", 10);

    let found = find(&target, 3, &AtomicBool::new(false));
    assert!(found.complete);
    assert_eq!(
        relatives(&found),
        [
            "debug/build/app/bbbbbbbbbbbbbbbb",
            "debug/incremental/app-old"
        ]
    );
    assert!(found.allocated_bytes() >= 8192 + 4096);
    assert!(found
        .units
        .iter()
        .all(|unit| unit.last_used < unit.used_before));
}

#[test]
fn an_idle_project_keeps_the_units_of_its_last_build() {
    // Nobody built for a month: the trail is measured from the last build,
    // not from today, so that build's units all stay.
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("target");
    build_unit(&target, "debug", "app", "aaaaaaaaaaaaaaaa", 30);
    build_unit(&target, "debug", "serde", "cccccccccccccccc", 31);
    build_unit(&target, "debug", "app", "bbbbbbbbbbbbbbbb", 60);

    let found = find(&target, 3, &AtomicBool::new(false));
    assert_eq!(relatives(&found), ["debug/build/app/bbbbbbbbbbbbbbbb"]);
}

#[test]
fn profiles_are_judged_separately() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("target");
    build_unit(&target, "debug", "app", "aaaaaaaaaaaaaaaa", 0);
    // The release build is a month old, but it is the newest release build.
    build_unit(&target, "release", "app", "bbbbbbbbbbbbbbbb", 30);
    assert!(find(&target, 3, &AtomicBool::new(false)).units.is_empty());
}

#[test]
fn a_legacy_layout_or_a_linked_unit_offers_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("target");
    let legacy = target.join("debug/build/app-0123456789abcdef/out");
    fs::create_dir_all(&legacy).unwrap();
    fs::write(legacy.join("x"), b"x").unwrap();
    assert!(find(&target, 1, &AtomicBool::new(false)).units.is_empty());

    build_unit(&target, "release", "app", "aaaaaaaaaaaaaaaa", 0);
    let outside = temp.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, target.join("release/build/app/bbbbbbbbbbbbbbbb"))
        .unwrap();
    assert!(find(&target, 1, &AtomicBool::new(false)).units.is_empty());
}

#[test]
fn a_unit_used_after_review_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("target");
    build_unit(&target, "debug", "app", "aaaaaaaaaaaaaaaa", 0);
    let stale = build_unit(&target, "debug", "app", "bbbbbbbbbbbbbbbb", 10);
    let found = find(&target, 3, &AtomicBool::new(false));
    let unit = found.units[0].clone();
    assert_eq!(refusal_now(&target, &unit), None);

    // A build reads the unit's fingerprint again.
    fs::read(stale.join("fingerprint/lib-package")).unwrap();
    age(&stale.join("fingerprint/lib-package"), 0);
    assert_eq!(
        refusal_now(&target, &unit),
        Some("A build used this unit after review.")
    );
}

#[test]
fn a_replaced_or_linked_unit_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("target");
    build_unit(&target, "debug", "app", "aaaaaaaaaaaaaaaa", 0);
    let stale = build_unit(&target, "debug", "app", "bbbbbbbbbbbbbbbb", 10);
    let unit = find(&target, 3, &AtomicBool::new(false)).units[0].clone();

    fs::remove_dir_all(&stale).unwrap();
    build_unit(&target, "debug", "app", "bbbbbbbbbbbbbbbb", 10);
    assert_eq!(
        refusal_now(&target, &unit),
        Some("The unit was replaced after review.")
    );

    #[cfg(unix)]
    {
        fs::remove_dir_all(&stale).unwrap();
        let outside = temp.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, &stale).unwrap();
        assert_eq!(
            refusal_now(&target, &unit),
            Some("A link was found inside the build folder.")
        );
    }

    let mut escaped = unit.clone();
    escaped.relative = PathBuf::from("../elsewhere/build/app/bbbbbbbbbbbbbbbb");
    assert_eq!(
        refusal_now(&target, &escaped),
        Some("Not a Cargo build unit.")
    );
}
