use crate::models::NeverCancelled;

use super::{measurement_for_metadata_error, SizeCalculator};
use neati_platform::path_algebra::PathFlavor;
use neati_platform::PlatformEnvironment;
use rayon::ThreadPoolBuilder;

/// One measurement outside a scan, under stated bounds and into stated
/// counters, on the pool or on this thread.
fn measure_with(
    path: &std::path::Path,
    exclusions: &[String],
    pool: Option<&rayon::ThreadPool>,
    environment: &PlatformEnvironment,
    limits: crate::scanner::ScanLimits,
    counters: &crate::scanner::TraversalCounters,
) -> super::PathMeasurement {
    let context = crate::scanner::WalkContext::new(
        environment,
        &NeverCancelled,
        limits,
        counters,
        &crate::scanner::NoRootProgress,
    );
    SizeCalculator::measure_path_in(path, exclusions, pool, &context)
}

/// A probe that cancels once it has been consulted `after` times.
struct CancelAfter {
    calls: std::sync::atomic::AtomicUsize,
    after: usize,
}

impl crate::models::CancellationProbe for CancelAfter {
    fn is_cancelled(&self) -> bool {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= self.after
    }
}

#[test]
fn pooled_and_inline_depth_limits_preserve_the_source_kind() {
    let fixture = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(fixture.path().join("nested")).unwrap();
    std::fs::write(fixture.path().join("nested/payload"), b"fixture").unwrap();
    let environment = PlatformEnvironment::simulated(PathFlavor::current()).with_home(
        if PathFlavor::current().is_windows() {
            r"Z:\NeatiFixtureHome"
        } else {
            "/neati-fixture-home"
        },
    );
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .unwrap();
    let limits = crate::scanner::ScanLimits {
        max_depth: 0,
        ..Default::default()
    };
    for workers in [None, Some(&pool)] {
        let measurement = measure_with(
            fixture.path(),
            &[],
            workers,
            &environment,
            limits,
            &crate::scanner::TraversalCounters::default(),
        );
        assert!(!measurement.complete);
        assert_eq!(
            measurement.inspection_issue,
            Some(crate::models::ScanGapKind::DepthLimit)
        );
        assert_eq!(measurement.size.logical, 0);
    }
}

#[test]
fn io_diagnostics_require_an_os_access_verdict_at_the_failed_path() {
    use super::{describe_inspection_error, inspection_issue_for_io};
    use crate::models::{PlatformKind, ScanGapKind};
    let env = PlatformEnvironment::simulated(PathFlavor::Posix)
        .with_roots(std::sync::Arc::new(
            neati_platform::paths::SimulatedPaths::new()
                .with_flavor(PathFlavor::Posix)
                .with_home("/fixture"),
        ))
        .with_platform(PlatformKind::Macos);
    let protected = std::path::Path::new("/fixture/Library/Mail/messages");
    let ordinary = std::path::Path::new("/fixture/cache");
    let denied = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "권한 없음");
    assert_eq!(
        inspection_issue_for_io(&env, protected, &denied),
        ScanGapKind::FullDiskAccess
    );
    assert_eq!(
        inspection_issue_for_io(&env, ordinary, &denied),
        ScanGapKind::PermissionDenied
    );
    let misleading = std::io::Error::other("permission denied; cancelled; depth limit");
    assert_eq!(
        inspection_issue_for_io(&env, protected, &misleading),
        ScanGapKind::IoError
    );
    assert!(!describe_inspection_error(&env, protected, &misleading).contains("System Settings"));
    let windows = PlatformEnvironment::simulated(PathFlavor::Windows).with_home(r"C:\fixture");
    assert_eq!(
        inspection_issue_for_io(&windows, protected, &denied),
        ScanGapKind::PermissionDenied
    );
}

#[test]
fn a_cancelled_scan_stops_the_walk_and_reports_an_incomplete_measurement() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().join("cache");
    std::fs::create_dir_all(root.join("nested")).unwrap();
    std::fs::write(root.join("first.bin"), vec![1u8; 100]).unwrap();
    std::fs::write(root.join("nested/second.bin"), vec![2u8; 200]).unwrap();
    let environment = PlatformEnvironment::simulated(PathFlavor::current()).with_home(
        if PathFlavor::current().is_windows() {
            r"Z:\NeatiFixtureHome"
        } else {
            "/neati-fixture-home"
        },
    );

    // The same tree measures completely when nothing cancels, which is what
    // makes the cancelled result below attributable to the probe.
    let complete = SizeCalculator::measure_path_full(&root, &[], &environment);
    assert!(complete.complete);
    assert_eq!(complete.size.logical, 300);

    // The walk stops at the next entry boundary and keeps what it observed.
    let cancelled = SizeCalculator::measure_path_full_with_cancellation(
        &root,
        &[],
        &environment,
        &CancelAfter {
            calls: std::sync::atomic::AtomicUsize::new(0),
            after: 1,
        },
    );
    assert!(!cancelled.complete, "a cancelled walk is never complete");
    assert_eq!(
        cancelled.skipped_entries, 1,
        "the interrupted entry is accounted for, not dropped"
    );
    let reason = cancelled
        .incomplete_reason
        .as_deref()
        .expect("a cancelled measurement explains itself");
    assert!(
        reason.contains("Scan cancelled"),
        "unexpected reason: {reason}"
    );
}

#[test]
fn metadata_errors_are_not_mistaken_for_missing_zero_byte_paths() {
    let root = tempfile::tempdir().unwrap();
    let environment = PlatformEnvironment::simulated(PathFlavor::current()).with_home(
        if PathFlavor::current().is_windows() {
            r"Z:\NeatiFixtureHome"
        } else {
            "/neati-fixture-home"
        },
    );

    let denied = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
    let measurement = measurement_for_metadata_error(root.path(), &denied, &environment);

    assert!(!measurement.complete);
    assert_eq!(measurement.skipped_entries, 1);
    assert!(measurement.incomplete_reason.is_some());
    assert_eq!(
        measurement.inspection_issue,
        Some(crate::models::ScanGapKind::PermissionDenied)
    );

    let missing = SizeCalculator::measure_path_full(root.path().join("missing"), &[], &environment);
    assert!(missing.complete);
    assert_eq!(missing.skipped_entries, 0);
}

#[test]
fn parallel_measurement_matches_sequential_safety_semantics() {
    let root = tempfile::tempdir().unwrap();
    let nested = root.path().join("nested");
    let excluded = root.path().join("excluded");
    let git = root.path().join(".git");
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(nested.join("child")).unwrap();
    std::fs::create_dir(&excluded).unwrap();
    std::fs::create_dir(&git).unwrap();
    std::fs::write(nested.join("one.bin"), vec![1u8; 8_192]).unwrap();
    std::fs::write(nested.join("child/two.bin"), vec![2u8; 4_096]).unwrap();
    std::fs::write(excluded.join("ignored.bin"), vec![3u8; 16_384]).unwrap();
    std::fs::write(git.join("protected.bin"), vec![4u8; 32_768]).unwrap();
    std::fs::write(outside.path().join("escape.bin"), vec![5u8; 65_536]).unwrap();

    // Only a POSIX host can create the untraversed symlink; the rest of the
    // safety semantics (exclusion, blacklist) hold on every platform.
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(outside.path(), root.path().join("outside-link")).unwrap();
    }

    let environment = PlatformEnvironment::simulated(PathFlavor::current()).with_home(
        if PathFlavor::current().is_windows() {
            r"Z:\NeatiFixtureHome"
        } else {
            "/neati-fixture-home"
        },
    );
    let exclusions = vec!["excluded".to_string()];
    let sequential = SizeCalculator::measure_path_full(root.path(), &exclusions, &environment);
    let pool = ThreadPoolBuilder::new().num_threads(4).build().unwrap();
    let counters = crate::scanner::TraversalCounters::default();
    let parallel = measure_with(
        root.path(),
        &exclusions,
        Some(&pool),
        &environment,
        crate::scanner::ScanLimits::default(),
        &counters,
    );

    assert_eq!(parallel, sequential);
    assert!(parallel.complete);
    let expected_files = 2 + usize::from(cfg!(unix));
    assert_eq!(
        parallel.file_count, expected_files,
        "two files plus (on unix) one untraversed symlink"
    );
    assert_eq!(
        parallel.skipped_entries, 2,
        "the named exclusion and the `.git` tree are deliberately not measured"
    );
}

#[test]
fn each_measurement_prepares_its_own_environment_and_reads_fresh_metadata() {
    let fixture = tempfile::tempdir().unwrap();
    let cache = fixture.path().join("cache");
    std::fs::create_dir_all(cache.join("keep")).unwrap();
    std::fs::write(cache.join("payload.bin"), vec![1u8; 1_024]).unwrap();
    std::fs::write(cache.join("keep/sentinel.bin"), vec![2u8; 2_048]).unwrap();
    let environment =
        PlatformEnvironment::simulated(PathFlavor::current()).with_home(if cfg!(windows) {
            r"Z:\NeatiFixtureHome"
        } else {
            "/neati-fixture-home"
        });
    // Windows TEMP may use an 8.3 spelling that an arbitrary XDG override
    // correctly refuses. Exercise the environment's stated temporary root
    // instead of weakening that override contract for a fixture.
    let excluded_environment = environment.clone().with_temp_dir(fixture.path());
    let included_root = fixture.path().join("other");
    let included_environment = environment.with_temp_dir(&included_root);
    let exclusions = vec!["${TEMP}/cache/keep".to_string()];
    assert_eq!(
        excluded_environment.expand_placeholder(&exclusions[0]),
        Some(cache.join("keep"))
    );
    assert_eq!(
        included_environment.expand_placeholder(&exclusions[0]),
        Some(included_root.join("cache/keep"))
    );
    let pool = ThreadPoolBuilder::new().num_threads(2).build().unwrap();
    for workers in [None, Some(&pool)] {
        std::fs::write(cache.join("payload.bin"), vec![1u8; 1_024]).unwrap();
        let measure = |environment: &PlatformEnvironment| {
            measure_with(
                &cache,
                &exclusions,
                workers,
                environment,
                crate::scanner::ScanLimits::default(),
                &crate::scanner::TraversalCounters::default(),
            )
        };
        let before = measure(&excluded_environment);
        assert!(before.complete);
        assert_eq!(before.size.logical, 1_024);
        assert_eq!(before.file_count, 1);
        assert_eq!(before.skipped_entries, 1);
        std::fs::write(cache.join("payload.bin"), vec![3u8; 4_096]).unwrap();
        let changed = measure(&excluded_environment);
        assert!(changed.complete);
        assert_eq!(changed.size.logical, 4_096);
        let included = measure(&included_environment);
        assert!(included.complete);
        assert_eq!(included.size.logical, 6_144);
        assert_eq!(included.file_count, 2);
        assert_eq!(included.skipped_entries, 0);
    }
}

/// The prune and model-inventory paths measure a cache around a mutation; a
/// walk that could not read part of the tree has to report that boundary
/// instead of returning a smaller number that looks complete.
#[test]
fn an_incomplete_provider_cache_measurement_is_reported() {
    let root = tempfile::tempdir().unwrap();
    let cache = root.path().join("_cacache");
    std::fs::create_dir_all(cache.join("Tool.app/Contents")).unwrap();
    std::fs::write(cache.join("content.bin"), vec![1u8; 8_192]).unwrap();
    std::fs::write(cache.join("Tool.app/Contents/payload"), vec![2u8; 4_096]).unwrap();

    let clean = root.path().join("clean-cache");
    std::fs::create_dir_all(clean.join(".git")).unwrap();
    std::fs::write(clean.join("content.bin"), vec![3u8; 1_024]).unwrap();

    let environment = PlatformEnvironment::simulated(PathFlavor::current()).with_home(
        if PathFlavor::current().is_windows() {
            r"Z:\NeatiFixtureHome"
        } else {
            "/neati-fixture-home"
        },
    );
    let bounded = SizeCalculator::measure_path_logged(&cache, &[], &environment);
    assert!(
        !bounded.complete,
        "the protected bundle is a boundary the walk cannot cross"
    );
    assert_eq!(bounded.skipped_entries, 1);
    assert!(bounded
        .incomplete_reason
        .as_deref()
        .is_some_and(|reason| reason.contains("Protected application bundle")));
    assert_eq!(bounded.size.logical, 8_192);
    assert_eq!(bounded.file_count, 1);

    // A skipped `.git` tree is a deliberate exclusion, not a boundary: the
    // measurement is complete and says how many entries it left out.
    let complete = SizeCalculator::measure_path_logged(&clean, &[], &environment);
    assert!(complete.complete);
    assert_eq!(complete.skipped_entries, 1);
    assert_eq!(complete.size.logical, 1_024);
}

/// Windows rules run on every runner: the stated flavor decides which
/// entries are protected, so the same fixture reports a different boundary
/// count for a Windows machine than for a POSIX one.
#[test]
fn windows_flavor_measurement_applies_the_stated_exclusions() {
    let root = tempfile::tempdir().unwrap();
    let cache = root.path().join("_cacache");
    std::fs::create_dir_all(cache.join(".git")).unwrap();
    std::fs::write(cache.join(".git/objects"), vec![1u8; 1_024]).unwrap();
    // A reserved device name is a Windows boundary, but Windows itself
    // cannot create every one of them, so the fixture states it only where
    // the host can hold it and the expectation follows.
    let _ = std::fs::create_dir_all(cache.join("con"));
    // Windows reports success for a reserved name without creating it, so
    // the fixture is what the filesystem actually holds.
    let reserved_created = std::fs::symlink_metadata(cache.join("con")).is_ok();
    if reserved_created {
        std::fs::write(cache.join("con/payload"), vec![2u8; 2_048]).unwrap();
    }
    std::fs::create_dir_all(cache.join("keep")).unwrap();
    std::fs::write(cache.join("keep/payload"), vec![3u8; 512]).unwrap();
    std::fs::write(cache.join("content.bin"), vec![4u8; 4_096]).unwrap();

    let exclusions = vec!["keep".to_string()];
    let windows = PlatformEnvironment::simulated(PathFlavor::Windows).with_home(
        if PathFlavor::Windows.is_windows() {
            r"Z:\NeatiFixtureHome"
        } else {
            "/neati-fixture-home"
        },
    );
    let measured = SizeCalculator::measure_path_full(&cache, &exclusions, &windows);

    assert_eq!(measured.file_count, 1, "only the readable file is counted");
    assert_eq!(measured.size.logical, 4_096);
    assert!(
        measured.complete,
        "a protected name is a deliberate boundary, not a read failure"
    );
    assert_eq!(
        measured.skipped_entries,
        2 + u64::from(reserved_created),
        "the exclusion, `.git`, and, where the host holds one, the reserved device name are not measured"
    );

    // The same tree on a POSIX machine has no reserved-device rule, so the
    // stated flavor is what decided the third boundary.
    let posix = PlatformEnvironment::simulated(PathFlavor::Posix).with_home(
        if PathFlavor::Posix.is_windows() {
            r"Z:\NeatiFixtureHome"
        } else {
            "/neati-fixture-home"
        },
    );
    let measured = SizeCalculator::measure_path_full(&cache, &exclusions, &posix);
    assert_eq!(
        measured.skipped_entries, 2,
        "POSIX protects the exclusion and `.git` only"
    );
    assert_eq!(
        measured.size.logical,
        4_096 + if reserved_created { 2_048 } else { 0 }
    );
}

/// A partial measurement never becomes an exact reclaim amount: the pair
/// reports `None` instead of a number the caller cannot defend.
#[test]
fn a_partial_measurement_never_becomes_an_exact_reclaim_amount() {
    use super::reclaimed_between;

    let root = tempfile::tempdir().unwrap();
    let cache = root.path().join("_cacache");
    std::fs::create_dir_all(cache.join("Tool.app/Contents")).unwrap();
    std::fs::write(cache.join("content.bin"), vec![1u8; 4_096]).unwrap();
    std::fs::write(cache.join("Tool.app/Contents/payload"), vec![2u8; 2_048]).unwrap();

    let clean = root.path().join("clean");
    std::fs::create_dir(&clean).unwrap();
    std::fs::write(clean.join("content.bin"), vec![3u8; 1_024]).unwrap();

    let environment = PlatformEnvironment::simulated(PathFlavor::current()).with_home(
        if PathFlavor::current().is_windows() {
            r"Z:\NeatiFixtureHome"
        } else {
            "/neati-fixture-home"
        },
    );
    let bounded = SizeCalculator::measure_path_full(&cache, &[], &environment);
    let complete = SizeCalculator::measure_path_full(&clean, &[], &environment);
    assert!(!bounded.complete);
    assert!(complete.complete);

    assert_eq!(reclaimed_between(&bounded, &complete), None);
    assert_eq!(reclaimed_between(&complete, &bounded), None);

    // Two complete measurements do produce the difference the caller
    // reports, on the same accounting the sizes use.
    let wiped = SizeCalculator::measure_path_full(&clean, &[], &environment);
    std::fs::remove_file(clean.join("content.bin")).unwrap();
    let emptied = SizeCalculator::measure_path_full(&clean, &[], &environment);
    assert!(emptied.complete);
    assert_eq!(
        reclaimed_between(&wiped, &emptied),
        Some(wiped.size.reclaimable())
    );
}

#[test]
fn exclusions_resolve_through_the_stated_environment() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    // The scanned tree is the literal profile `Downloads` folder. Scanning
    // the profile root itself is refused by the blacklist, and the point
    // here is which location a known-folder exclusion resolves to, so the
    // tree sits one level below the stated home.
    let scanned = home.join("Downloads");
    let kept = scanned.join("keep");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("keep.bin"), vec![1u8; 4_096]).unwrap();
    std::fs::write(scanned.join("other.bin"), vec![2u8; 8_192]).unwrap();

    // When the environment states a redirected Downloads folder outside the
    // literal profile, `~/Downloads/keep` must resolve there and stop
    // excluding the identically named folder inside this tree.
    let redirected = root.path().join("redirected/Downloads");
    std::fs::create_dir_all(&redirected).unwrap();
    let simulated = |redirect: bool| {
        let environment =
            PlatformEnvironment::simulated(PathFlavor::current()).with_roots(std::sync::Arc::new(
                neati_platform::paths::SimulatedPaths::new()
                    .with_flavor(PathFlavor::current())
                    .with_home(&home),
            ));
        if redirect {
            environment.with_known_folder(neati_platform::KnownFolder::Downloads, &redirected)
        } else {
            environment
        }
    };

    let exclusions = vec!["~/Downloads/keep".to_string()];

    let redirected_environment = simulated(true);
    assert!(!SizeCalculator::is_excluded(
        &kept,
        &exclusions,
        &redirected_environment,
    ));

    // Exclusion resolution still follows the stated folder. Generic cache
    // measurement must independently refuse the now-protected Downloads tree.
    let literal_environment = simulated(false);
    assert!(SizeCalculator::is_excluded(
        &kept,
        &exclusions,
        &literal_environment
    ));
    let literal = SizeCalculator::measure_path_full(&scanned, &exclusions, &literal_environment);
    assert_eq!(literal.file_count, 0);
    assert!(literal.skipped_entries > 0);
}

/// A wide tree is measured within the traversal's stated bound, and the
/// bound changes only how the work is scheduled, never what it counts.
#[test]
fn a_wide_tree_stays_within_the_stated_directory_task_bound() {
    const DIRECTORIES: usize = 48;
    const FILES_PER_DIRECTORY: usize = 3;

    let root = tempfile::tempdir().unwrap();
    for directory in 0..DIRECTORIES {
        let path = root.path().join(format!("cache-{directory:03}"));
        std::fs::create_dir(&path).unwrap();
        for file in 0..FILES_PER_DIRECTORY {
            std::fs::write(path.join(format!("entry-{file}.bin")), vec![1u8; 1_024]).unwrap();
        }
    }
    let environment = PlatformEnvironment::simulated(PathFlavor::current()).with_home(
        if PathFlavor::current().is_windows() {
            r"Z:\NeatiFixtureHome"
        } else {
            "/neati-fixture-home"
        },
    );
    let pool = ThreadPoolBuilder::new().num_threads(4).build().unwrap();

    // One outstanding directory task is the smallest bound that still makes
    // progress, so the peak it reports is exact rather than a race.
    let single = crate::scanner::TraversalCounters::default();
    let serial = measure_with(
        root.path(),
        &[],
        Some(&pool),
        &environment,
        crate::scanner::ScanLimits::bounded(8, 1),
        &single,
    );
    assert!(serial.complete);
    assert_eq!(single.peak_outstanding_directory_tasks(), 1);
    assert_eq!(
        single.directories_read(),
        (DIRECTORIES + 1) as u64,
        "the root and every child directory are read exactly once"
    );
    assert_eq!(
        single.visited_entries(),
        (DIRECTORIES + DIRECTORIES * FILES_PER_DIRECTORY + 1) as u64,
        "each directory entry is visited once, plus the root itself"
    );

    // A wider bound may fan out, and it never exceeds the number it states.
    let fanned = crate::scanner::TraversalCounters::default();
    let parallel = measure_with(
        root.path(),
        &[],
        Some(&pool),
        &environment,
        crate::scanner::ScanLimits::bounded(8, 4),
        &fanned,
    );
    assert!(
        fanned.peak_outstanding_directory_tasks() <= 4,
        "the walk never keeps more directory tasks outstanding than it states: {}",
        fanned.peak_outstanding_directory_tasks()
    );

    assert_eq!(serial.size, parallel.size);
    assert_eq!(serial.file_count, parallel.file_count);
    assert_eq!(serial.skipped_entries, parallel.skipped_entries);
    assert_eq!(serial.complete, parallel.complete);

    // A host without a shared pool must report the same traversal facts.
    // Scheduling may change; the meaning of visited_entries may not.
    let inline_counters = crate::scanner::TraversalCounters::default();
    let inline = measure_with(
        root.path(),
        &[],
        None,
        &environment,
        crate::scanner::ScanLimits::bounded(8, 4),
        &inline_counters,
    );
    assert_eq!(inline, serial);
    assert_eq!(
        inline_counters.visited_entries(),
        single.visited_entries(),
        "visited entries are filesystem facts, not a consequence of whether a pool exists"
    );
    assert_eq!(
        inline_counters.directories_read(),
        single.directories_read(),
        "directory reads are identical whichever scheduler executes the walk"
    );
}

/// A tree deeper than the stated limit reports what it did not take rather
/// than quietly measuring less, and it reports the same reason whichever
/// walk runs it.
#[test]
fn a_tree_deeper_than_the_limit_is_reported_not_silently_skipped() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("shallow.bin"), vec![1u8; 1_024]).unwrap();
    let mut nested = root.path().to_path_buf();
    for level in 0..5 {
        nested.push(format!("level-{level}"));
    }
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(nested.join("deep.bin"), vec![2u8; 2_048]).unwrap();

    let environment = PlatformEnvironment::simulated(PathFlavor::current()).with_home(
        if PathFlavor::current().is_windows() {
            r"Z:\NeatiFixtureHome"
        } else {
            "/neati-fixture-home"
        },
    );
    for pool in [
        None,
        Some(ThreadPoolBuilder::new().num_threads(4).build().unwrap()),
    ] {
        let counters = crate::scanner::TraversalCounters::default();
        let measurement = measure_with(
            root.path(),
            &[],
            pool.as_ref(),
            &environment,
            crate::scanner::ScanLimits::bounded(2, 4),
            &counters,
        );
        assert!(!measurement.complete);
        assert_eq!(
            measurement.file_count, 1,
            "only the file inside the stated depth is measured"
        );
        assert!(measurement.skipped_entries >= 1);
        assert!(
            measurement
                .incomplete_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("depth limit")),
            "the reason names the limit: {:?}",
            measurement.incomplete_reason
        );
    }
}
