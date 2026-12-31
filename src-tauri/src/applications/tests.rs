#[test]
fn gradle_java_ownership_distinguishes_other_java_apps_and_unknown_arguments() {
    use neati_core::domain::cleanup::RunningProcessPolicy;
    let guard = RunningProcessPolicy::none().with_gradle_owner();
    let mut snapshot = super::RunningApplications::from_process_names(["java".into()]);
    assert_eq!(snapshot.running_executables(&guard), None);
    snapshot.gradle_state_known = true;
    snapshot.observe_gradle_command("java", &["java".into(), "com.example.Server".into()]);
    assert_eq!(snapshot.running_executables(&guard), Some(vec![]));
    snapshot.observe_gradle_command(
        "java",
        &[
            "java".into(),
            "org.gradle.launcher.daemon.bootstrap.GradleDaemon".into(),
        ],
    );
    assert_eq!(
        snapshot.running_executables(&guard),
        Some(vec!["Gradle".into()])
    );
    snapshot.observe_gradle_command("java", &[]);
    assert_eq!(snapshot.running_executables(&guard), None);
}

use super::scan::{is_neati_app, is_neati_identity, match_candidate};
use super::*;
use crate::models::AppInstallSource;
use neati_core::domain::cleanup::RunningProcessPolicy;

#[test]
fn inferred_cache_owners_match_bundle_boundaries_and_exact_process_names() {
    let mut snapshot = RunningApplications::from_process_names(["Finder".into(), "parsecd".into()]);
    snapshot.bundle_ids = vec!["com.example.editor".into()];
    snapshot.bundle_names = vec!["Example Editor".into()];
    for owner in [
        "com.example.editor",
        "com.example.editor.helper",
        "Example Editor",
        "com.apple.parsecd",
    ] {
        let guard = RunningProcessPolicy::none().with_cache_owner(owner.into());
        assert!(
            !snapshot.running_executables(&guard).unwrap().is_empty(),
            "{owner}"
        );
    }
    for owner in [
        "com.example.editorial",
        "Example Editor-old",
        "com.apple.parsecd-helper",
    ] {
        let guard = RunningProcessPolicy::none().with_cache_owner(owner.into());
        assert_eq!(
            snapshot.running_executables(&guard),
            Some(Vec::new()),
            "{owner}"
        );
    }
    snapshot.bundle_state_known = false;
    assert_eq!(
        snapshot.running_executables(
            &RunningProcessPolicy::none().with_cache_owner("com.example.other".into())
        ),
        None
    );
    assert_eq!(
        snapshot.running_executables(&RunningProcessPolicy::guarding(vec!["not-running".into()])),
        Some(Vec::new())
    );
    assert_eq!(
        RunningApplications::default().running_executables(
            &RunningProcessPolicy::none().with_cache_owner("com.apple.parsecd".into())
        ),
        None
    );
}

#[cfg(not(target_os = "windows"))]
#[test]
fn flat_system_process_does_not_invalidate_unrelated_cache_owners() {
    let temp = tempfile::tempdir().unwrap();
    let system_library = temp.path().join("System/Library");
    let bundle = system_library.join("CoreServices/liquiddetectiond.app");
    fs::create_dir_all(&bundle).unwrap();
    let executable = bundle.join("liquiddetectiond");
    fs::write(&executable, b"fixture executable").unwrap();
    let mut snapshot =
        RunningApplications::from_process_names(["Finder".into(), "liquiddetectiond".into()]);
    snapshot.observe_bundle(&bundle, &executable, &system_library);
    let guard = |owner: &str| RunningProcessPolicy::none().with_cache_owner(owner.into());
    assert_eq!(
        snapshot.running_executables(&guard("com.apple.python")),
        Some(vec![])
    );
    assert_eq!(
        snapshot.running_executables(&guard("com.apple.liquiddetectiond")),
        Some(vec!["liquiddetectiond".into()])
    );
    assert_eq!(
        snapshot.running_executables(&guard("liquiddetectiond")),
        Some(vec!["liquiddetectiond".into()])
    );

    // A restarted payload owner is still refused by the execution port.
    snapshot.process_names.push("python".into());
    assert_eq!(
        neati_core::domain::cleanup::RunningProcessProbe::running(
            &snapshot,
            &guard("com.apple.python")
        ),
        Some(vec!["python".into()])
    );
}

#[cfg(not(target_os = "windows"))]
#[test]
fn missing_or_malformed_real_bundle_metadata_stays_unknown() {
    let temp = tempfile::tempdir().unwrap();
    let system_library = temp.path().join("System/Library");
    for (relative, executable_relative, metadata) in [
        (
            "System/Library/Services/Conventional.app",
            "Contents/MacOS/tool",
            None,
        ),
        (
            "System/Library/Services/Malformed.app",
            "tool",
            Some("Contents/Info.plist"),
        ),
        (
            "System/Library/Services/FlatWithMetadata.app",
            "tool",
            Some("Info.plist"),
        ),
        ("System/Library-lookalike/Flat.app", "tool", None),
        ("Applications/Flat.app", "tool", None),
        ("System/Library/Services/Nested.app", "bin/tool", None),
    ] {
        let bundle = temp.path().join(relative);
        let executable = bundle.join(executable_relative);
        fs::create_dir_all(executable.parent().unwrap()).unwrap();
        fs::write(&executable, b"fixture").unwrap();
        if let Some(metadata) = metadata {
            let path = bundle.join(metadata);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"malformed plist").unwrap();
        }
        let mut snapshot = RunningApplications::from_process_names(["tool".into()]);
        snapshot.observe_bundle(&bundle, &executable, &system_library);
        assert_eq!(
            snapshot.running_executables(
                &RunningProcessPolicy::none().with_cache_owner("com.apple.python".into())
            ),
            None,
            "{relative}"
        );
    }
}

use neati_platform::path_algebra::PathFlavor;
use std::io::Write;
#[cfg(not(target_os = "windows"))]
use std::sync::Arc;

#[test]
fn one_process_snapshot_distinguishes_running_from_unknown_owner() {
    let guard = RunningProcessPolicy::guarding(vec!["Brave Browser Helper".into()]);
    assert_eq!(
        RunningApplications::default().running_executables(&guard),
        None
    );
    let observed = RunningApplications::from_process_names([
        "Brave Browser Helper".into(),
        "unrelated".into(),
    ]);
    assert_eq!(
        observed.running_executables(&guard),
        Some(vec!["Brave Browser Helper".into()])
    );
}

#[test]
fn stopped_scan_does_not_launch_an_open_file_read_or_change_fresh_callers() {
    #[derive(Debug)]
    struct Count(std::sync::Arc<std::sync::atomic::AtomicUsize>);
    impl neati_platform::open_files::OpenFileProbe for Count {
        fn observe(&self, _: &Path) -> neati_platform::open_files::OpenFileState {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            neati_platform::open_files::OpenFileState::Idle
        }
    }
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let processes = RunningApplications::from_process_names(["fixture-idle".into()])
        .with_open_file_probe(std::sync::Arc::new(Count(calls.clone())));
    let guard = RunningProcessPolicy::none().with_open_files(PathBuf::from("/fixture/unit"));
    assert_eq!(
        processes.running_executables_with_cancellation(&guard, &|| true),
        None
    );
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(processes.running_executables(&guard), Some(Vec::new()));
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(processes.running_executables(&guard), Some(Vec::new()));
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[test]
fn process_snapshot_supports_windows_names_and_fails_closed_when_empty() {
    let guard = RunningProcessPolicy::guarding(vec!["Cursor.exe".into()]);
    let observed = RunningApplications::from_process_names([
        "CURSOR.EXE".into(),
        "Cursor.exe.backup".into(),
        "other.exe".into(),
    ]);
    assert_eq!(
        observed.running_executables(&guard),
        Some(vec!["CURSOR.EXE".into()])
    );
    assert_eq!(
        RunningApplications::from_process_names([String::new()]).running_executables(&guard),
        None
    );
    assert_eq!(
        observed.running_executables(&RunningProcessPolicy::guarding(vec!["Codex.exe".into()])),
        Some(Vec::new())
    );
}

#[test]
fn native_process_snapshot_reports_a_known_table_on_this_platform() {
    let absent = RunningProcessPolicy::guarding(vec!["neati-fixture-nonexistent-owner".into()]);
    assert_eq!(
        RunningApplications::probe().running_executables(&absent),
        Some(Vec::new())
    );
}
#[cfg(not(target_os = "windows"))]
use neati_platform::paths::SimulatedPaths;

#[cfg(not(target_os = "windows"))]
#[derive(Default)]
struct FailingAppFsProbe {
    metadata_failure: Option<PathBuf>,
    read_dir_failure: Option<PathBuf>,
}

#[cfg(not(target_os = "windows"))]
impl super::AppFsProbe for FailingAppFsProbe {
    fn symlink_metadata(&self, path: &Path) -> std::io::Result<fs::Metadata> {
        if self.metadata_failure.as_deref() == Some(path) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "simulated metadata refusal",
            ));
        }
        fs::symlink_metadata(path)
    }

    fn read_dir(&self, path: &Path) -> std::io::Result<fs::ReadDir> {
        if self.read_dir_failure.as_deref() == Some(path) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "simulated directory refusal",
            ));
        }
        fs::read_dir(path)
    }
}

#[cfg(not(target_os = "windows"))]
fn write_test_bundle(bundle: &Path, name: &str) {
    let contents = bundle.join("Contents");
    fs::create_dir_all(&contents).unwrap();
    fs::write(
        contents.join("Info.plist"),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>CFBundleName</key><string>{name}</string><key>CFBundleIdentifier</key><string>com.example.{name}</string></dict></plist>"#
        ),
    )
    .unwrap();
    fs::write(contents.join("payload.bin"), b"visible payload").unwrap();
}

/// A POSIX environment stating the reviewed system root and the profile.
#[cfg(not(target_os = "windows"))]
fn environment_with_roots(system_root: &Path, home: &Path) -> PlatformEnvironment {
    PlatformEnvironment::simulated(PathFlavor::current()).with_roots(Arc::new(
        SimulatedPaths::new()
            .with_flavor(PathFlavor::current())
            .with_home(home)
            .with_program_files(system_root),
    ))
}

#[cfg(not(target_os = "windows"))]
#[test]
fn scan_uses_the_stated_application_roots_and_nothing_else() {
    let temp = tempfile::tempdir().unwrap();
    let system_root = temp.path().join("reviewed-applications");
    let profile = temp.path().join("profile");
    fs::create_dir_all(system_root.join("Reviewed.app")).unwrap();
    fs::create_dir_all(profile.join("Applications/Profile.app")).unwrap();
    fs::create_dir_all(temp.path().join("elsewhere/Unstated.app")).unwrap();

    let environment = environment_with_roots(&system_root, &profile);
    let inventory = ApplicationScanner::scan(&environment);
    let mut names = inventory
        .records
        .values()
        .map(|record| record.app.name.clone())
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(names, vec!["Profile".to_string(), "Reviewed".to_string()]);

    // Without a stated system root, a bundle elsewhere is not inventoried
    // even though the host has one.
    let profile_only = PlatformEnvironment::simulated(PathFlavor::current()).with_roots(Arc::new(
        SimulatedPaths::new()
            .with_flavor(PathFlavor::current())
            .with_home(&profile),
    ));
    let inventory = ApplicationScanner::scan(&profile_only);
    let names = inventory
        .records
        .values()
        .map(|record| record.app.name.clone())
        .collect::<Vec<_>>();
    assert_eq!(names, vec!["Profile".to_string()]);
}

#[test]
fn windows_flavor_reports_an_empty_inventory() {
    let inventory = ApplicationScanner::scan(&PlatformEnvironment::simulated(PathFlavor::Windows));

    assert!(inventory.records.is_empty());
    assert!(!inventory.inventory_id.is_empty());
}

#[cfg(not(target_os = "windows"))]
#[test]
fn unresolved_posix_application_roots_report_unavailable_inventory() {
    let inventory = ApplicationScanner::scan(&PlatformEnvironment::simulated(PathFlavor::Posix));

    assert!(inventory.records.is_empty());
    assert_eq!(inventory.quality, ObservationQuality::Unavailable);
    assert_eq!(inventory.skipped_entry_count, 1);
    assert!(inventory.incomplete_reasons[0].contains("resolve"));
}

#[test]
fn exact_bundle_identifier_is_high_confidence() {
    let (confidence, _) = match_candidate(
        AppRelatedKind::Preference,
        "com.example.Editor.plist",
        Some("com.example.Editor"),
        "Editor",
    )
    .unwrap();
    assert_eq!(confidence, AppRelatedConfidence::High);
}

#[test]
fn substring_match_is_rejected() {
    assert!(match_candidate(
        AppRelatedKind::ApplicationSupport,
        "Editor Pro Backup",
        Some("com.example.Editor"),
        "Editor",
    )
    .is_none());
}

#[test]
fn group_container_is_never_high_confidence() {
    let (confidence, _) = match_candidate(
        AppRelatedKind::GroupContainer,
        "group.com.example.Editor",
        Some("group.com.example.Editor"),
        "Editor",
    )
    .unwrap();
    assert_eq!(confidence, AppRelatedConfidence::Shared);
}

#[test]
fn recognizes_the_configured_neati_bundle_identifier() {
    assert!(is_neati_identity("neati", None));
    assert!(is_neati_identity("neati", None));
    assert!(is_neati_identity("Renamed", Some("com.neati.desktop")));
    assert!(!is_neati_identity("Neat", None));
    let app = InstalledApp {
        id: "neati".to_string(),
        name: "Renamed App".to_string(),
        bundle_id: Some("com.neati.desktop".to_string()),
        version: None,
        display_path: "/Applications/Renamed App.app".to_string(),
        executable_name: None,
        logical_size: 0,
        allocated_size: 0,
        modified_at: None,
        last_opened_at: None,
        install_source: AppInstallSource::ApplicationBundle,
        is_running: false,
        is_system_protected: false,
        quality: ObservationQuality::Fresh,
        size_quality: ObservationQuality::Fresh,
        incomplete_reason: None,
        skipped_entries: 0,
    };
    assert!(is_neati_app(&app));
}

#[test]
fn dedicated_app_size_measurement_counts_files_without_following_symlinks() {
    let temp = tempfile::tempdir().unwrap();
    let bundle = temp.path().join("Example.app");
    fs::create_dir_all(bundle.join("Contents")).unwrap();
    let mut file = fs::File::create(bundle.join("Contents/payload.bin")).unwrap();
    file.write_all(&[7; 4096]).unwrap();
    drop(file);
    // A second real file proves the walk descends the bundle on every
    // platform, so the assertion below is never vacuous.
    let mut nested = fs::File::create(bundle.join("Contents/nested.bin")).unwrap();
    nested.write_all(&[9; 1024]).unwrap();
    drop(nested);
    // A directory outside the bundle whose contents must never be counted.
    let outside = temp.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    let mut escape = fs::File::create(outside.join("secret.bin")).unwrap();
    escape.write_all(&[1; 8192]).unwrap();
    drop(escape);

    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, bundle.join("Contents/escape")).unwrap();

    let measurement = measure_path_without_symlinks(&bundle);
    assert_eq!(measurement.logical_size, 4096 + 1024);
    assert!(measurement.allocated_size > 0);
    assert!(measurement.complete);
    assert_eq!(measurement.quality(), ObservationQuality::Fresh);
    assert_eq!(measurement.skipped_entries, 0);
}

#[test]
fn unreadable_root_reports_unavailable_measurement() {
    let nonexistent = PathBuf::from("/nonexistent/path/for/test/Example.app");
    let measurement = measure_path_without_symlinks(&nonexistent);
    assert_eq!(measurement.quality(), ObservationQuality::Unavailable);
    assert_eq!(measurement.logical_size, 0);
    assert!(!measurement.complete);
    assert!(measurement.incomplete_reason.is_some());
    assert_eq!(measurement.skipped_entries, 1);
}

#[cfg(unix)]
#[test]
fn app_scan_with_symlinked_root_treats_it_as_an_intentional_exclusion() {
    let temp = tempfile::tempdir().unwrap();
    let real_apps = temp.path().join("real_apps");
    fs::create_dir_all(&real_apps).unwrap();
    let symlink_root = temp.path().join("Applications");

    std::os::unix::fs::symlink(&real_apps, &symlink_root).unwrap();

    let environment = PlatformEnvironment::simulated(PathFlavor::Posix).with_home(temp.path());
    let inventory = ApplicationScanner::scan(&environment);

    assert_eq!(inventory.skipped_entry_count, 0);
    assert_eq!(inventory.quality, ObservationQuality::Fresh);
    assert!(inventory.incomplete_reasons.is_empty());
}

#[cfg(not(target_os = "windows"))]
#[test]
fn app_scan_retains_readable_records_when_another_root_cannot_be_read() {
    let temp = tempfile::tempdir().unwrap();
    let system_root = temp.path().join("system-applications");
    let profile = temp.path().join("profile");
    let profile_apps = profile.join("Applications");
    fs::create_dir_all(&system_root).unwrap();
    write_test_bundle(&profile_apps.join("Readable.app"), "Readable");

    let environment = environment_with_roots(&system_root, &profile);
    let probe = FailingAppFsProbe {
        read_dir_failure: Some(system_root.clone()),
        ..Default::default()
    };
    let inventory = ApplicationScanner::scan_with(&environment, &probe);

    assert_eq!(inventory.records.len(), 1);
    assert_eq!(inventory.quality, ObservationQuality::Partial);
    assert_eq!(inventory.skipped_entry_count, 1);
    assert!(inventory
        .incomplete_reasons
        .iter()
        .any(|reason| reason.contains(&system_root.display().to_string())));
}

#[cfg(not(target_os = "windows"))]
#[test]
fn app_scan_retains_bundle_with_lower_bound_size_when_child_metadata_fails() {
    let temp = tempfile::tempdir().unwrap();
    let system_root = temp.path().join("system-applications");
    let profile = temp.path().join("profile");
    let bundle = profile.join("Applications/Partial.app");
    fs::create_dir_all(&system_root).unwrap();
    write_test_bundle(&bundle, "Partial");
    let refused_child = bundle.join("Contents/refused.bin");
    fs::write(&refused_child, vec![7; 4_096]).unwrap();

    let environment = environment_with_roots(&system_root, &profile);
    let probe = FailingAppFsProbe {
        metadata_failure: Some(refused_child),
        ..Default::default()
    };
    let inventory = ApplicationScanner::scan_with(&environment, &probe);

    assert_eq!(inventory.records.len(), 1);
    let app = &inventory.records.values().next().unwrap().app;
    assert_eq!(app.size_quality, ObservationQuality::Partial);
    assert!(app.allocated_size > 0);
    assert_eq!(app.skipped_entries, 1);
    assert_eq!(inventory.quality, ObservationQuality::Partial);
}

#[cfg(unix)]
#[test]
fn app_scan_with_corrupt_info_plist_marks_app_and_inventory_partial() {
    let temp = tempfile::tempdir().unwrap();
    let apps = temp.path().join("Applications");
    let bundle = apps.join("Broken.app");
    let contents = bundle.join("Contents");
    fs::create_dir_all(&contents).unwrap();
    fs::write(contents.join("Info.plist"), b"invalid binary or xml plist").unwrap();
    fs::write(contents.join("payload.bin"), b"binary").unwrap();

    let environment = PlatformEnvironment::simulated(PathFlavor::Posix).with_home(temp.path());
    let inventory = ApplicationScanner::scan(&environment);

    assert_eq!(inventory.records.len(), 1);
    let record = inventory.records.values().next().unwrap();
    assert_eq!(record.app.quality, ObservationQuality::Partial);
    assert_eq!(record.app.size_quality, ObservationQuality::Fresh);
    assert!(record
        .app
        .incomplete_reason
        .as_deref()
        .unwrap()
        .contains("Failed to parse Info.plist"));
    assert_eq!(inventory.quality, ObservationQuality::Partial);
    assert!(inventory.skipped_entry_count >= 1);
}

#[cfg(unix)]
#[test]
fn app_inspect_with_unreadable_related_root_reports_incomplete_and_warning() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let apps = home.join("Applications");
    let bundle = apps.join("Simple.app");
    let contents = bundle.join("Contents");
    fs::create_dir_all(&contents).unwrap();
    fs::write(contents.join("payload.bin"), b"binary").unwrap();

    let environment = PlatformEnvironment::simulated(PathFlavor::Posix).with_home(home);
    let inventory = ApplicationScanner::scan(&environment);
    assert_eq!(inventory.records.len(), 1);
    let app_id = inventory.records.keys().next().unwrap();

    let library = home.join("Library");
    let app_support = library.join("Application Support");
    fs::create_dir_all(&app_support).unwrap();

    let probe = FailingAppFsProbe {
        read_dir_failure: Some(app_support),
        ..Default::default()
    };

    let inspection =
        ApplicationScanner::inspect_with(&environment, &inventory, app_id, &probe).unwrap();

    assert!(inspection.inspection.incomplete);
    assert!(inspection
        .inspection
        .warnings
        .iter()
        .any(|w| w.contains("Could not read related data directory")));
}

#[test]
fn a_running_bundle_owns_its_namespaces_and_their_children() {
    let running = RunningApplications::from_ids(vec![
        "com.example.App".to_string(),
        "com.other.Tool".to_string(),
        "com.example.App".to_string(),
    ]);
    assert_eq!(running.owner_of("com.example.app"), Some("com.example.app"));
    assert_eq!(
        running.owner_of("com.example.app.helper"),
        Some("com.example.app"),
        "an application's per-process caches belong to the application"
    );
    assert_eq!(running.owner_of("com.other.Tool"), Some("com.other.tool"));
    assert_eq!(running.owner_of("com.example.application"), None);
    assert_eq!(running.owner_of("com.example.apphelper"), None);
    assert_eq!(running.owner_of("com.someone.else"), None);

    // An empty probe (no application running, or another platform) owns
    // nothing rather than everything.
    let none = RunningApplications::default();
    assert!(none.is_empty());
    assert_eq!(none.owner_of("com.example.app"), None);
}

/// Bundle ownership is a macOS fact. On any other platform the probe must
/// still exist, type-check, and answer "nothing is running" — rather than
/// make every scan pay for a process-table pass whose answer cannot match
/// a cache namespace.
#[cfg(not(target_os = "macos"))]
#[test]
fn the_probe_is_inert_where_bundles_do_not_exist() {
    assert!(RunningApplications::probe().is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn the_bundle_of_an_executable_is_the_application_that_runs_it() {
    assert_eq!(
        app_bundle_of(Path::new(
            "/Applications/Example.app/Contents/MacOS/Example"
        )),
        Some(Path::new("/Applications/Example.app"))
    );
    assert_eq!(
        app_bundle_of(Path::new(
            "/Applications/Example.app/Contents/Frameworks/Helper.app/Contents/MacOS/Helper"
        )),
        Some(Path::new(
            "/Applications/Example.app/Contents/Frameworks/Helper.app"
        ))
    );
    assert_eq!(app_bundle_of(Path::new("/usr/bin/git")), None);
    assert_eq!(
        app_bundle_of(Path::new("/Applications/Example/bin/tool")),
        None
    );
}

#[cfg(unix)]
#[test]
fn data_of_an_id_two_apps_claim_is_never_selected() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let install = |name: &str, id: &str| {
        let contents = home.join(format!("Applications/{name}.app/Contents"));
        fs::create_dir_all(&contents).unwrap();
        let mut info = plist::Dictionary::new();
        info.insert("CFBundleIdentifier".into(), Value::String(id.into()));
        Value::Dictionary(info)
            .to_file_xml(contents.join("Info.plist"))
            .unwrap();
    };
    let data = home.join("Library/Application Support/com.example.Notes");
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("notes.db"), b"mine").unwrap();
    let environment = PlatformEnvironment::simulated(PathFlavor::Posix).with_home(home);
    let selected = || {
        let inventory = ApplicationScanner::scan(&environment);
        let (id, _) = inventory
            .records
            .iter()
            .find(|(_, record)| record.path.ends_with("Copycat.app"))
            .unwrap();
        let inspected = ApplicationScanner::inspect(&environment, &inventory, id).unwrap();
        inspected
            .inspection
            .related_items
            .iter()
            .map(|item| item.selected_by_default)
            .collect::<Vec<_>>()
    };

    install("Copycat", "com.example.notes");
    install("Copycat", "com.example.Notes");
    assert_eq!(selected(), [true], "the only app with this id");
    install("Notes", "com.example.notes");
    assert_eq!(selected(), [false]);
}
