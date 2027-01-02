//! The use case against fake driven ports: no filesystem, no services.

use std::sync::{Arc, Mutex};

use crate::models::{
    ArtifactOwnershipEvidence, Category, CategoryResult, CleanStatus, DeveloperArtifact,
    DeveloperArtifactKind, DeveloperArtifactScanResult, DeveloperArtifactStatus,
    DeveloperEcosystem, FileSize, ObservationQuality, RiskTier, ScanItem, ScanResult,
};
use crate::services::ports::{ActivityPort, PortFuture, Silent};

use super::ports::*;
use super::selection::{project_reference, Source};
use super::OneButtonClean;

type Calls = Mutex<Vec<(String, Vec<String>)>>;

struct FakeCaches {
    current: Option<ScanResult>,
    scans: Mutex<u32>,
    scan: ScanResult,
    chosen: Vec<String>,
    report: Result<RemovalReport, String>,
    removals: Calls,
}

impl CacheCleanup for FakeCaches {
    fn current(&self) -> Option<ScanResult> {
        self.current.clone()
    }

    fn scan(&self, _: Arc<dyn ActivityPort>) -> PortFuture<'_, Result<ScanResult, String>> {
        Box::pin(async move {
            *self.scans.lock().unwrap() += 1;
            Ok(self.scan.clone())
        })
    }

    fn one_button_ids(&self, _: &ScanResult) -> Result<Vec<String>, String> {
        Ok(self.chosen.clone())
    }

    fn remove(
        &self,
        scan_id: String,
        ids: Vec<String>,
        _: Arc<dyn ActivityPort>,
    ) -> PortFuture<'_, Result<RemovalReport, String>> {
        Box::pin(async move {
            self.removals.lock().unwrap().push((scan_id, ids));
            self.report.clone()
        })
    }
}

struct FakeWorktrees {
    inventory: crate::models::WorktreeInventory,
    removals: Calls,
    enabled: bool,
    scans: Mutex<u32>,
    refuse: Option<String>,
}

impl WorktreeCleanup for FakeWorktrees {
    fn rule_enabled(&self) -> bool {
        self.enabled
    }

    fn current(&self) -> Option<crate::models::WorktreeInventory> {
        None
    }

    fn scan(
        &self,
        _: Arc<dyn ActivityPort>,
    ) -> PortFuture<'_, Result<crate::models::WorktreeInventory, String>> {
        Box::pin(async move {
            *self.scans.lock().unwrap() += 1;
            Ok(self.inventory.clone())
        })
    }

    fn remove(
        &self,
        scan_id: String,
        ids: Vec<String>,
        _: Arc<dyn ActivityPort>,
    ) -> PortFuture<'_, Result<RemovalReport, String>> {
        Box::pin(async move {
            self.removals.lock().unwrap().push((scan_id, ids.clone()));
            if let Some(message) = &self.refuse {
                return Err(message.clone());
            }
            Ok(RemovalReport {
                reclaimed_bytes: 5000,
                units: ids.iter().map(|id| removed(id)).collect(),
            })
        })
    }
}

fn reported(backend_id: &str, status: CleanStatus, message: &str) -> UnitReport {
    UnitReport {
        backend_id: backend_id.to_string(),
        status,
        message: message.to_string(),
    }
}

fn removed(backend_id: &str) -> UnitReport {
    reported(backend_id, CleanStatus::Success, "")
}

fn worktree(
    id: &str,
    state: crate::models::WorktreeState,
    selected: bool,
) -> crate::models::WorktreeItem {
    crate::models::WorktreeItem {
        id: id.to_string(),
        repository: "/Users/me/code/app".into(),
        path: format!("/Users/me/code/{id}"),
        name: id.to_string(),
        branch: Some("feature".into()),
        head: "abc1234".into(),
        agent: None,
        allocated_bytes: 5000,
        file_count: 10,
        measurement_complete: true,
        last_activity: None,
        state,
        reason: None,
        ignored_files: Vec::new(),
        selected_by_default: selected,
    }
}

fn no_worktrees() -> Arc<FakeWorktrees> {
    Arc::new(FakeWorktrees {
        inventory: crate::models::WorktreeInventory {
            scan_id: "worktrees-1".into(),
            repositories: 0,
            items: Vec::new(),
            refused: Vec::new(),
            idle_days: 14,
            rule_enabled: false,
        },
        removals: Mutex::new(Vec::new()),
        enabled: false,
        scans: Mutex::new(0),
        refuse: None,
    })
}

struct FakeProjects {
    inventory: ProjectInventory,
    report: Result<RemovalReport, String>,
    scans: Mutex<u32>,
    removals: Calls,
}

impl ProjectCleanup for FakeProjects {
    fn current(&self) -> Option<ProjectInventory> {
        None
    }

    fn scan(&self, _: Arc<dyn ActivityPort>) -> PortFuture<'_, Result<ProjectInventory, String>> {
        Box::pin(async move {
            *self.scans.lock().unwrap() += 1;
            Ok(self.inventory.clone())
        })
    }

    fn remove(
        &self,
        scan_id: String,
        ids: Vec<String>,
        _: Arc<dyn ActivityPort>,
    ) -> PortFuture<'_, Result<RemovalReport, String>> {
        Box::pin(async move {
            self.removals.lock().unwrap().push((scan_id, ids));
            self.report.clone()
        })
    }
}

fn item(id: &str, bytes: u64) -> ScanItem {
    let mut item = ScanItem::mock(
        id,
        "test_sig",
        id,
        Category::System,
        RiskTier::Safe,
        format!("/Users/me/Library/Caches/{id}"),
        FileSize::new(bytes, Some(bytes)),
        1,
    );
    item.disposition = item.derive_disposition();
    item
}

fn scan(items: Vec<ScanItem>) -> ScanResult {
    let mut category = CategoryResult {
        category: Category::System,
        display_name: Category::System.display_name().to_string(),
        total_bytes: 0,
        cleanable_bytes: 0,
        safe_bytes: 0,
        rebuild_bytes: 0,
        manual_bytes: 0,
        quality: ObservationQuality::Fresh,
        skipped_entry_count: 0,
        incomplete_item_count: 0,
        eligibility: Default::default(),
        suppressed_duplicate_count: 0,
        suppressed_duplicate_bytes: 0,
        suppressed_overlap_count: 0,
        suppressed_overlap_bytes: 0,
        ambiguous_overlap_count: 0,
        ambiguous_overlap_bytes: 0,
        items: Vec::new(),
    };
    for item in &items {
        category.eligibility.add(item);
    }
    let eligibility = category.eligibility.clone();
    category.items = items;
    ScanResult {
        cancelled: false,
        metrics: Default::default(),
        scan_id: "cache-scan".to_string(),
        valid_for_seconds: ScanResult::VALID_FOR_SECONDS,
        started_at: 0,
        finished_at: 0,
        total_bytes: 0,
        cleanable_bytes: 0,
        safe_bytes: 0,
        rebuild_bytes: 0,
        manual_bytes: 0,
        categories: vec![category],
        incomplete_reasons: Vec::new(),
        gaps: Vec::new(),
        spans: Vec::new(),
        quality: ObservationQuality::Fresh,
        skipped_entry_count: 0,
        incomplete_item_count: 0,
        eligibility,
        suppressed_duplicate_count: 0,
        suppressed_duplicate_bytes: 0,
        suppressed_overlap_count: 0,
        suppressed_overlap_bytes: 0,
        ambiguous_overlap_count: 0,
        ambiguous_overlap_bytes: 0,
    }
}

fn artifact(id: &str, path: &str, bytes: u64, selected_by_default: bool) -> DeveloperArtifact {
    DeveloperArtifact {
        id: id.to_string(),
        workspace_id: "workspace".to_string(),
        project_name: "app".to_string(),
        ecosystem: DeveloperEcosystem::Rust,
        kind: DeveloperArtifactKind::CargoTarget,
        path: path.to_string(),
        logical_bytes: bytes,
        allocated_bytes: bytes,
        file_count: 1,
        newest_mtime: None,
        rebuild_hint: None,
        evidence: Vec::new(),
        ownership: ArtifactOwnershipEvidence::VerifiedGenerated,
        status: DeveloperArtifactStatus::Complete,
        incomplete_reason: None,
        selected_by_default,
        reviewable: true,
        project_last_activity: None,
        clean_inclusion: if selected_by_default {
            crate::models::CleanInclusion::Included
        } else {
            crate::models::CleanInclusion::NotOffered
        },
        other_files: Some(Vec::new()),
    }
}

struct World {
    caches: Arc<FakeCaches>,
    projects: Arc<FakeProjects>,
    use_case: OneButtonClean,
}

/// Caches `a`, `b`, `c` with the backend choosing `a` and `c`; one idle build
/// output and one dependency folder the backend did not preselect.
fn world() -> World {
    let caches = Arc::new(FakeCaches {
        current: None,
        scans: Mutex::new(0),
        scan: scan(vec![item("a", 100), item("b", 200), item("c", 300)]),
        chosen: vec!["a".to_string(), "c".to_string()],
        report: Ok(RemovalReport {
            reclaimed_bytes: 100,
            units: vec![removed("a")],
        }),
        removals: Mutex::new(Vec::new()),
    });
    let projects = Arc::new(FakeProjects {
        inventory: ProjectInventory {
            folders: vec!["/Users/me/code".to_string()],
            refused: Vec::new(),
            result: Some(DeveloperArtifactScanResult {
                scan_id: "project-scan".to_string(),
                items: vec![
                    artifact("t1", "/Users/me/code/app/target", 1000, true),
                    artifact("n1", "/Users/me/code/app/node_modules", 50, false),
                ],
                discovered_count: 2,
                measured_count: 2,
                skipped_entries: 0,
                cancelled: false,
                truncated: false,
                uninspected: Vec::new(),
            }),
        },
        report: Ok(RemovalReport {
            reclaimed_bytes: 1000,
            units: vec![removed("t1")],
        }),
        scans: Mutex::new(0),
        removals: Mutex::new(Vec::new()),
    });
    let use_case = OneButtonClean::new(caches.clone(), projects.clone(), no_worktrees());
    World {
        caches,
        projects,
        use_case,
    }
}

fn preview(world: &World, request: CleanRequest) -> Result<CleanPreview, OneButtonError> {
    tauri::async_runtime::block_on(world.use_case.preview(request, Arc::new(Silent)))
}

fn references(preview: &CleanPreview) -> Vec<&str> {
    preview
        .chosen
        .iter()
        .map(|candidate| candidate.reference.as_str())
        .collect()
}

#[test]
fn the_preview_is_exactly_the_backend_set_and_removes_nothing() {
    let world = world();
    let preview = preview(&world, CleanRequest::default()).expect("preview");
    let target = project_reference("/Users/me/code/app/target");
    assert_eq!(references(&preview), ["a", "c", target.as_str()]);
    assert_eq!(preview.total_bytes, 100 + 300 + 1000);
    // The dependency folder is reported for review, never chosen.
    assert_eq!(preview.review.items, 1);
    assert_eq!(preview.review.bytes, 50);
    assert!(world.caches.removals.lock().unwrap().is_empty());
    assert!(world.projects.removals.lock().unwrap().is_empty());
}

#[test]
fn an_unknown_reference_refuses_before_any_removal() {
    let world = world();
    let refused = preview(
        &world,
        CleanRequest {
            only: vec!["b".to_string()],
            ..CleanRequest::default()
        },
    );
    // `b` exists in the scan, but the backend did not choose it.
    assert_eq!(
        refused.expect_err("not in the set"),
        OneButtonError::UnknownReferences(vec!["b".to_string()])
    );
    assert!(world.caches.removals.lock().unwrap().is_empty());
}

#[test]
fn execution_submits_only_the_chosen_ids_with_their_own_scan() {
    let world = world();
    let preview = preview(
        &world,
        CleanRequest {
            skip: vec!["c".to_string()],
            ..CleanRequest::default()
        },
    )
    .expect("preview");
    let outcome =
        tauri::async_runtime::block_on(world.use_case.execute(&preview, Arc::new(Silent)))
            .expect("execute");
    assert_eq!(
        *world.caches.removals.lock().unwrap(),
        [("cache-scan".to_string(), vec!["a".to_string()])]
    );
    assert_eq!(
        *world.projects.removals.lock().unwrap(),
        [("project-scan".to_string(), vec!["t1".to_string()])]
    );
    assert_eq!(outcome.reclaimed_bytes, 1100);
    assert_eq!(outcome.count(CleanStatus::Success), 2);
    assert_eq!(outcome.left().count(), 0);
}

#[derive(Default)]
struct Turns(Mutex<Vec<Source>>);

impl ActivityPort for Turns {
    fn report(&self, _: crate::services::ports::Activity) {}
    fn entered(&self, group: Source) {
        self.0.lock().unwrap().push(group);
    }
}

#[test]
fn a_run_says_which_group_it_is_on_and_skips_empty_ones() {
    let world = world();
    let turns = Arc::new(Turns::default());
    let preview = tauri::async_runtime::block_on(
        world
            .use_case
            .preview(CleanRequest::default(), turns.clone()),
    )
    .expect("a preview");
    assert_eq!(
        turns.0.lock().unwrap().split_off(0),
        [Source::Cache, Source::Project]
    );
    let projects: Vec<String> = preview
        .chosen
        .iter()
        .filter(|unit| unit.source == Source::Project)
        .map(|unit| unit.reference.clone())
        .collect();
    let narrowed = preview.narrowed_to(&projects).expect("a narrowing");
    let _ = tauri::async_runtime::block_on(world.use_case.execute(&narrowed, turns.clone()));
    assert_eq!(*turns.0.lock().unwrap(), [Source::Project]);
}

/// A part that stopped midway is not a success, and one that was left alone is
/// not a failure. Each unit comes back once, under the reference a person saw.
#[test]
fn every_unit_ends_in_exactly_one_way() {
    let mut world = world();
    let caches = Arc::new(FakeCaches {
        report: Ok(RemovalReport {
            reclaimed_bytes: 40,
            units: vec![
                reported("a", CleanStatus::Partial, "Some of it is locked."),
                reported("c", CleanStatus::Failed, "Permission denied."),
            ],
        }),
        current: None,
        scans: Mutex::new(0),
        scan: world.caches.scan.clone(),
        chosen: world.caches.chosen.clone(),
        removals: Mutex::new(Vec::new()),
    });
    let projects = Arc::new(FakeProjects {
        inventory: world.projects.inventory.clone(),
        report: Ok(RemovalReport {
            reclaimed_bytes: 0,
            units: vec![reported("t1", CleanStatus::Skipped, "A build is using it.")],
        }),
        scans: Mutex::new(0),
        removals: Mutex::new(Vec::new()),
    });
    world.use_case = OneButtonClean::new(caches, projects, no_worktrees());
    let preview = preview(&world, CleanRequest::default()).expect("preview");
    let outcome =
        tauri::async_runtime::block_on(world.use_case.execute(&preview, Arc::new(Silent)))
            .expect("execute");

    let target = project_reference("/Users/me/code/app/target");
    let ended: Vec<(&str, CleanStatus, &str)> = outcome
        .units
        .iter()
        .map(|unit| (unit.reference.as_str(), unit.status, unit.message.as_str()))
        .collect();
    assert_eq!(
        ended,
        [
            ("a", CleanStatus::Partial, "Some of it is locked."),
            ("c", CleanStatus::Failed, "Permission denied."),
            (
                target.as_str(),
                CleanStatus::Skipped,
                "A build is using it."
            ),
        ]
    );
    assert_eq!(outcome.reclaimed_bytes, 40);
    assert_eq!(outcome.count(CleanStatus::Success), 0);
    assert_eq!(outcome.left().count(), 3);
}

#[test]
fn a_source_left_out_is_never_scanned_or_touched() {
    let world = world();
    let preview = preview(
        &world,
        CleanRequest {
            projects: false,
            ..CleanRequest::default()
        },
    )
    .expect("preview");
    assert_eq!(*world.projects.scans.lock().unwrap(), 0);
    assert!(preview.projects.is_none());
    tauri::async_runtime::block_on(world.use_case.execute(&preview, Arc::new(Silent)))
        .expect("execute");
    assert!(world.projects.removals.lock().unwrap().is_empty());
}

#[test]
fn an_empty_selection_executes_nothing() {
    let world = world();
    let target = project_reference("/Users/me/code/app/target");
    let preview = preview(
        &world,
        CleanRequest {
            skip: vec!["a".to_string(), "c".to_string(), target],
            ..CleanRequest::default()
        },
    )
    .expect("preview");
    assert!(preview.chosen.is_empty());
    let outcome =
        tauri::async_runtime::block_on(world.use_case.execute(&preview, Arc::new(Silent)))
            .expect("execute");
    assert_eq!(outcome, CleanOutcome::default());
    assert!(world.caches.removals.lock().unwrap().is_empty());
    assert!(world.projects.removals.lock().unwrap().is_empty());
}

#[test]
fn reuse_takes_the_current_scan_and_only_then() {
    let mut world = world();
    let mut held = world.caches.scan.clone();
    held.scan_id = "held-scan".to_string();
    let caches = Arc::new(FakeCaches {
        current: Some(held),
        scans: Mutex::new(0),
        scan: world.caches.scan.clone(),
        chosen: vec!["a".to_string()],
        report: Ok(RemovalReport::default()),
        removals: Mutex::new(Vec::new()),
    });
    world.use_case = OneButtonClean::new(caches.clone(), world.projects.clone(), no_worktrees());

    let reused = preview(
        &world,
        CleanRequest {
            reuse_current: true,
            ..CleanRequest::default()
        },
    )
    .expect("preview");
    assert_eq!(reused.caches.expect("caches").scan_id, "held-scan");
    assert_eq!(
        *caches.scans.lock().unwrap(),
        0,
        "a valid held scan is reused"
    );

    let fresh = preview(&world, CleanRequest::default()).expect("preview");
    assert_eq!(fresh.caches.expect("caches").scan_id, "cache-scan");
    assert_eq!(*caches.scans.lock().unwrap(), 1, "without reuse it scans");
}

fn sessions(ttl: std::time::Duration) -> (Arc<FakeCaches>, super::sessions::OneButtonSessions) {
    let World {
        caches, use_case, ..
    } = world();
    (
        caches,
        super::sessions::OneButtonSessions::with_ttl(Arc::new(use_case), ttl),
    )
}

fn caches_request() -> CleanRequest {
    CleanRequest {
        projects: false,
        ..CleanRequest::default()
    }
}

#[test]
fn a_held_preview_runs_once() {
    let (caches, sessions) = sessions(super::sessions::PREVIEW_TTL);
    let (id, shown) =
        tauri::async_runtime::block_on(sessions.preview(caches_request(), Arc::new(Silent)))
            .expect("preview");
    assert_eq!(shown.chosen.len(), 2);
    tauri::async_runtime::block_on(sessions.execute(id, Arc::new(Silent))).expect("first run");
    assert_eq!(
        tauri::async_runtime::block_on(sessions.execute(id, Arc::new(Silent))),
        Err(OneButtonError::PreviewExpired),
        "a replayed id must not run again"
    );
    assert_eq!(caches.removals.lock().unwrap().len(), 1);
    assert_eq!(sessions.held_count(), 0);
}

#[test]
fn an_expired_or_unknown_preview_removes_nothing() {
    let (caches, sessions) = sessions(std::time::Duration::ZERO);
    let (id, _) =
        tauri::async_runtime::block_on(sessions.preview(caches_request(), Arc::new(Silent)))
            .expect("preview");
    for submitted in [id, uuid::Uuid::new_v4()] {
        assert_eq!(
            tauri::async_runtime::block_on(sessions.execute(submitted, Arc::new(Silent))),
            Err(OneButtonError::PreviewExpired)
        );
    }
    assert!(caches.removals.lock().unwrap().is_empty());
}

#[test]
fn the_preview_store_is_capped() {
    let (_, sessions) = sessions(super::sessions::PREVIEW_TTL);
    for _ in 0..(super::sessions::PREVIEW_CAP + 3) {
        tauri::async_runtime::block_on(sessions.preview(caches_request(), Arc::new(Silent)))
            .expect("preview");
    }
    assert_eq!(sessions.held_count(), super::sessions::PREVIEW_CAP);
}

#[test]
fn finished_worktrees_join_the_set_only_when_the_rule_selected_them() {
    use crate::models::WorktreeState;
    let mut world = world();
    let worktrees = Arc::new(FakeWorktrees {
        inventory: crate::models::WorktreeInventory {
            scan_id: "worktrees-1".into(),
            repositories: 1,
            items: vec![
                worktree("worktree:aaaaaaaaaaaa", WorktreeState::Finished, true),
                worktree("worktree:bbbbbbbbbbbb", WorktreeState::Finished, false),
                worktree("worktree:cccccccccccc", WorktreeState::HasChanges, false),
            ],
            refused: Vec::new(),
            idle_days: 14,
            rule_enabled: true,
        },
        removals: Mutex::new(Vec::new()),
        enabled: true,
        scans: Mutex::new(0),
        refuse: None,
    });
    world.use_case = OneButtonClean::new(
        world.caches.clone(),
        world.projects.clone(),
        worktrees.clone(),
    );
    let preview = preview(
        &world,
        CleanRequest {
            caches: false,
            projects: false,
            ..CleanRequest::default()
        },
    )
    .expect("preview");
    assert_eq!(references(&preview), ["worktree:aaaaaaaaaaaa"]);
    // The finished one the rule left out waits for review; a dirty one is
    // not a pending decision.
    assert_eq!(preview.review.items, 1);
    assert_eq!(preview.review.bytes, 5000);
    assert!(worktrees.removals.lock().unwrap().is_empty());

    let outcome =
        tauri::async_runtime::block_on(world.use_case.execute(&preview, Arc::new(Silent)))
            .expect("execute");
    assert_eq!(outcome.count(CleanStatus::Success), 1);
    assert_eq!(outcome.reclaimed_bytes, 5000);
    assert_eq!(
        worktrees.removals.lock().unwrap().as_slice(),
        [(
            "worktrees-1".to_string(),
            vec!["worktree:aaaaaaaaaaaa".to_string()]
        )]
    );

    let skipped = preview_with_skip(&world, "worktree:aaaaaaaaaaaa");
    assert!(skipped.chosen.is_empty());
}

fn preview_with_skip(world: &World, reference: &str) -> CleanPreview {
    preview(
        world,
        CleanRequest {
            caches: false,
            projects: false,
            skip: vec![reference.to_string()],
            ..CleanRequest::default()
        },
    )
    .expect("narrowed preview")
}

fn finished_worktrees(enabled: bool, refuse: Option<&str>) -> Arc<FakeWorktrees> {
    use crate::models::WorktreeState;
    Arc::new(FakeWorktrees {
        inventory: crate::models::WorktreeInventory {
            scan_id: "worktrees-1".into(),
            repositories: 1,
            items: vec![worktree(
                "worktree:aaaaaaaaaaaa",
                WorktreeState::Finished,
                enabled,
            )],
            refused: Vec::new(),
            idle_days: 14,
            rule_enabled: enabled,
        },
        removals: Mutex::new(Vec::new()),
        enabled,
        scans: Mutex::new(0),
        refuse: refuse.map(str::to_string),
    })
}

#[test]
fn worktrees_are_not_scanned_for_clean_while_the_rule_is_off() {
    let mut world = world();
    let worktrees = finished_worktrees(false, None);
    world.use_case = OneButtonClean::new(
        world.caches.clone(),
        world.projects.clone(),
        worktrees.clone(),
    );
    let preview = preview(&world, CleanRequest::default()).expect("preview");
    assert!(preview.worktrees.is_none());
    assert_eq!(*worktrees.scans.lock().unwrap(), 0);

    // Listing them is still possible.
    let listed = preview_inventory(&world);
    assert!(listed.worktrees.is_some());
    assert!(listed.chosen.is_empty());
    assert_eq!(*worktrees.scans.lock().unwrap(), 1);
}

/// A finished worktree with a build folder in it, and another project's. Git
/// recorded the worktree in another case than the disk shows.
fn world_with_a_build_in_a_worktree() -> (World, Arc<FakeWorktrees>) {
    let mut world = world();
    let mut inventory = world.projects.inventory.clone();
    inventory
        .result
        .as_mut()
        .expect("a scan")
        .items
        .push(artifact(
            "t2",
            "/Users/me/code/worktree:aaaaaaaaaaaa/target",
            4000,
            true,
        ));
    let projects = Arc::new(FakeProjects {
        inventory,
        report: world.projects.report.clone(),
        scans: Mutex::new(0),
        removals: Mutex::new(Vec::new()),
    });
    let mut worktrees = Arc::into_inner(finished_worktrees(true, None)).expect("unshared");
    worktrees.inventory.items[0].path = "/Users/me/Code/Worktree:aaaaaaaaaaaa".to_string();
    let worktrees = Arc::new(worktrees);
    world.use_case = OneButtonClean::new(world.caches.clone(), projects.clone(), worktrees.clone());
    world.projects = projects;
    (world, worktrees)
}

const WORKTREE: &str = "worktree:aaaaaaaaaaaa";

fn build_in_it() -> String {
    project_reference("/Users/me/code/worktree:aaaaaaaaaaaa/target")
}

fn narrowed(world: &World, only: &[&str], skip: &[&str]) -> Result<CleanPreview, OneButtonError> {
    let named = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
    preview(
        world,
        CleanRequest {
            only: named(only),
            skip: named(skip),
            ..CleanRequest::default()
        },
    )
}

#[test]
fn a_build_left_out_of_a_run_is_not_removed_with_its_worktree() {
    let (world, worktrees) = world_with_a_build_in_a_worktree();
    let refused = narrowed(&world, &[], &[&build_in_it()]).expect_err("refused");
    let OneButtonError::LeftOutInside(held) = &refused else {
        panic!("{refused:?}");
    };
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].left_out.reference, build_in_it());
    assert_eq!(held[0].within.reference, WORKTREE);
    let message = refused.to_string();
    assert!(
        message.contains(&build_in_it()) && message.contains(WORKTREE),
        "both are named: {message}"
    );
    // The whole run is refused, not only the part that would lose something.
    assert!(world.caches.removals.lock().unwrap().is_empty());
    assert!(world.projects.removals.lock().unwrap().is_empty());
    assert!(worktrees.removals.lock().unwrap().is_empty());
}

#[test]
fn a_build_inside_a_chosen_worktree_counts_and_runs_once() {
    let (world, worktrees) = world_with_a_build_in_a_worktree();
    let preview = narrowed(&world, &[], &[]).expect("the whole set");
    let other = project_reference("/Users/me/code/app/target");
    assert_eq!(references(&preview), ["a", "c", other.as_str(), WORKTREE]);
    assert_eq!(preview.total_bytes, 100 + 300 + 1000 + 5000);
    assert_eq!(
        preview.covered,
        [super::selection::Covered {
            reference: build_in_it(),
            within: WORKTREE.to_string(),
        }]
    );
    tauri::async_runtime::block_on(world.use_case.execute(&preview, Arc::new(Silent)))
        .expect("execute");
    assert_eq!(
        *world.projects.removals.lock().unwrap(),
        [("project-scan".to_string(), vec!["t1".to_string()])]
    );
    assert_eq!(
        *worktrees.removals.lock().unwrap(),
        [("worktrees-1".to_string(), vec![WORKTREE.to_string()])]
    );
}

#[test]
fn a_worktree_left_out_keeps_its_build_unless_that_is_named() {
    let (world, worktrees) = world_with_a_build_in_a_worktree();
    let other = project_reference("/Users/me/code/app/target");
    let without = narrowed(&world, &[], &[WORKTREE]).expect("narrowed");
    assert_eq!(references(&without), ["a", "c", other.as_str()]);
    let whole = narrowed(&world, &[WORKTREE], &[]).expect("narrowed");
    assert_eq!(references(&whole), [WORKTREE]);

    let part = narrowed(&world, &[&build_in_it()], &[]).expect("narrowed");
    assert_eq!(references(&part), [build_in_it().as_str()]);
    tauri::async_runtime::block_on(world.use_case.execute(&part, Arc::new(Silent)))
        .expect("execute");
    assert_eq!(
        *world.projects.removals.lock().unwrap(),
        [("project-scan".to_string(), vec!["t2".to_string()])]
    );
    assert!(worktrees.removals.lock().unwrap().is_empty());
}

#[test]
fn units_picked_on_screen_keep_what_goes_with_them() {
    let (world, _) = world_with_a_build_in_a_worktree();
    let shown = narrowed(&world, &[], &[]).expect("the whole set");
    let picked = shown.narrowed_to(&[WORKTREE.to_string()]).expect("picked");
    assert_eq!(references(&picked), [WORKTREE]);
    assert_eq!(picked.covered, shown.covered);
    let other = shown.narrowed_to(&["a".to_string()]).expect("picked");
    assert!(other.covered.is_empty());
    // A part of a cache that the person unticked refuses the run around it.
    let mut caches = shown.clone();
    caches.chosen[1].path = format!("{}/part", caches.chosen[0].path);
    assert!(matches!(
        caches.narrowed_to(&["a".to_string()]),
        Err(OneButtonError::LeftOutInside(_))
    ));
}

fn preview_inventory(world: &World) -> CleanPreview {
    preview(
        world,
        CleanRequest {
            caches: false,
            projects: false,
            worktree_inventory: true,
            ..CleanRequest::default()
        },
    )
    .expect("listing")
}

#[test]
fn a_worktree_refusal_keeps_what_earlier_parts_removed() {
    let mut world = world();
    let worktrees = finished_worktrees(
        true,
        Some("These worktrees were found by an older scan. Scan again."),
    );
    world.use_case = OneButtonClean::new(
        world.caches.clone(),
        world.projects.clone(),
        worktrees.clone(),
    );
    let preview = preview(&world, CleanRequest::default()).expect("preview");
    let outcome =
        tauri::async_runtime::block_on(world.use_case.execute(&preview, Arc::new(Silent)))
            .expect("the run reports instead of failing");
    assert_eq!(
        outcome.count(CleanStatus::Success),
        2,
        "caches and projects still count"
    );
    let left: Vec<_> = outcome.left().collect();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].reference, "worktree:aaaaaaaaaaaa");
    assert_eq!(left[0].status, CleanStatus::Failed);
    assert!(left[0].message.contains("older scan"));
}

#[test]
fn a_refused_project_part_still_reports_the_removed_caches() {
    let mut world = world();
    let refusal = "The project folders changed. Scan again.";
    world.projects = Arc::new(FakeProjects {
        inventory: world.projects.inventory.clone(),
        report: Err(refusal.to_string()),
        scans: Mutex::new(0),
        removals: Mutex::new(Vec::new()),
    });
    world.use_case =
        OneButtonClean::new(world.caches.clone(), world.projects.clone(), no_worktrees());
    let preview = preview(&world, CleanRequest::default()).expect("preview");
    let outcome =
        tauri::async_runtime::block_on(world.use_case.execute(&preview, Arc::new(Silent)))
            .expect("removed caches are reported");
    assert_eq!(outcome.count(CleanStatus::Success), 1);
    assert_eq!(outcome.reclaimed_bytes, 100);
    let left: Vec<_> = outcome.left().collect();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].message, refusal);
}

#[test]
fn a_run_that_was_refused_before_removing_anything_says_so_once() {
    let mut world = world();
    let refusal = "The scan is out of date. Scan again.";
    world.caches = Arc::new(FakeCaches {
        current: None,
        scans: Mutex::new(0),
        scan: world.caches.scan.clone(),
        chosen: world.caches.chosen.clone(),
        report: Err(refusal.to_string()),
        removals: Mutex::new(Vec::new()),
    });
    world.use_case =
        OneButtonClean::new(world.caches.clone(), world.projects.clone(), no_worktrees());
    let request = CleanRequest {
        projects: false,
        ..CleanRequest::default()
    };
    let preview = preview(&world, request).expect("preview");
    let error = tauri::async_runtime::block_on(world.use_case.execute(&preview, Arc::new(Silent)))
        .expect_err("nothing was removed");
    assert_eq!(error, OneButtonError::Unavailable(refusal.to_string()));
}

/// A part that was refused whole must not swallow why another part left a
/// unit alone.
#[test]
fn a_refused_part_does_not_hide_what_another_part_said() {
    let mut world = world();
    world.caches = Arc::new(FakeCaches {
        current: None,
        scans: Mutex::new(0),
        scan: world.caches.scan.clone(),
        chosen: vec!["a".to_string()],
        report: Ok(RemovalReport {
            reclaimed_bytes: 0,
            units: vec![reported("a", CleanStatus::Skipped, "Its app is open.")],
        }),
        removals: Mutex::new(Vec::new()),
    });
    world.projects = Arc::new(FakeProjects {
        inventory: world.projects.inventory.clone(),
        report: Err("The project folders changed. Scan again.".to_string()),
        scans: Mutex::new(0),
        removals: Mutex::new(Vec::new()),
    });
    world.use_case =
        OneButtonClean::new(world.caches.clone(), world.projects.clone(), no_worktrees());
    let preview = preview(&world, CleanRequest::default()).expect("preview");
    let outcome =
        tauri::async_runtime::block_on(world.use_case.execute(&preview, Arc::new(Silent)))
            .expect("both parts are reported");
    let said: Vec<&str> = outcome.left().map(|unit| unit.message.as_str()).collect();
    assert_eq!(
        said,
        [
            "Its app is open.",
            "The project folders changed. Scan again."
        ]
    );
}
