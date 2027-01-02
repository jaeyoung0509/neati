use super::*;
#[cfg(unix)]
use std::path::Path;

#[cfg(unix)]
struct FixtureUse {
    state: Mutex<TemporaryUsageState>,
    trash: PathBuf,
    moves: Mutex<Vec<(PathBuf, bool)>>,
    change_during_probe: AtomicBool,
    pause_after_move: Mutex<Option<(std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>)>>,
}
#[cfg(unix)]
impl TemporaryUsePort for FixtureUse {
    fn observe(&self, _: &PlatformEnvironment, path: &Path) -> TemporaryUsageObservation {
        if self.change_during_probe.swap(false, Ordering::SeqCst) {
            std::fs::write(path.join("payload"), b"changed during probe").unwrap();
        }
        let mut observation = native::unknown_usage("Fixture use observation");
        observation.state = *self.state.lock().unwrap();
        observation
    }
    fn remove_unit(
        &self,
        environment: &PlatformEnvironment,
        reviewed: &TemporaryUnitSnapshot,
        accept_unknown: bool,
        _: Option<&Path>,
        _: &dyn neati_platform::RemovalBackend,
    ) -> Result<(), RemovalError> {
        native::recheck_temporary_unit(environment, reviewed, &AtomicBool::new(false))
            .map_err(RemovalError::Kept)?;
        let destination = self.trash.join(reviewed.path.file_name().unwrap());
        std::fs::rename(&reviewed.path, &destination)
            .map_err(|error| RemovalError::Failed(error.to_string()))?;
        self.moves
            .lock()
            .unwrap()
            .push((reviewed.path.clone(), accept_unknown));
        if let Some((started, release)) = self.pause_after_move.lock().unwrap().take() {
            started.send(()).unwrap();
            release.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        Ok(())
    }
}

/// Large enough that a review lists it instead of only counting it.
#[cfg(unix)]
const LISTED: &[u8] = &[1; 2 << 20];

#[cfg(unix)]
fn fixture() -> (
    tempfile::TempDir,
    PathBuf,
    TemporaryStorageService,
    Arc<FixtureUse>,
) {
    let directory = tempfile::tempdir().unwrap();
    let base = directory.path().canonicalize().unwrap();
    let root = base.join("temporary");
    let trash = base.join("fixture-trash");
    let unit = root.join("unclassified-worktree");
    std::fs::create_dir_all(unit.join(".git")).unwrap();
    std::fs::create_dir_all(&trash).unwrap();
    std::fs::write(unit.join("payload"), LISTED).unwrap();
    let environment = PlatformEnvironment::simulated(neati_platform::PathFlavor::Posix)
        .with_platform(PlatformKind::Macos)
        .with_temp_dir(&root)
        .with_current_user_id(unsafe { libc::geteuid() });
    let use_port = Arc::new(FixtureUse {
        state: Mutex::new(TemporaryUsageState::UnableToDetermine),
        trash,
        moves: Mutex::new(vec![]),
        change_during_probe: AtomicBool::new(false),
        pause_after_move: Mutex::new(None),
    });
    let mut service = TemporaryStorageService::new(
        Arc::new(environment),
        StorageOperationGate::default(),
        Arc::new(ExecutionBudgets::new()),
        Arc::new(neati_platform::MockRemovalBackend::new()),
    );
    service.use_port = use_port.clone();
    (directory, unit, service, use_port)
}

#[cfg(unix)]
fn consent() -> TemporaryReviewConsent {
    TemporaryReviewConsent {
        confirmed: true,
        accept_unknown_usage: true,
        accept_source_loss: true,
    }
}

#[cfg(unix)]
#[tokio::test]
async fn exact_unknown_review_moves_only_selected_fixture_and_cannot_replay() {
    let (_directory, unit, service, port) = fixture();
    let result = service
        .scan(Arc::new(|_: TemporaryStorageEvent| {}))
        .await
        .unwrap();
    assert_eq!(result.items.len(), 1);
    assert!(!result.items[0].selected_by_default);
    assert_eq!(
        result.items[0].usage.state,
        TemporaryUsageState::UnableToDetermine
    );
    assert!(result.items[0]
        .contents
        .contains(&neati_core::domain::storage::TemporaryContentKind::GitMetadata));
    let preview = service
        .prepare(&result.scan_id, &[result.items[0].options[0].id.clone()])
        .await
        .unwrap();
    assert!(preview.has_unknown_usage && preview.has_whole_folders);
    assert_eq!(preview.selected[0].path, unit.to_string_lossy());
    let outcome = service.execute(preview.id, consent()).await.unwrap();
    assert_eq!(outcome.removed_count, 1);
    assert!(!unit.exists());
    assert!(port.trash.join("unclassified-worktree/payload").exists());
    assert_eq!(port.moves.lock().unwrap()[0], (unit, true));
    assert!(service.execute(preview.id, consent()).await.is_err());
    assert!(!service.executions.request(&preview.id.to_string()));
}

#[cfg(unix)]
#[tokio::test]
async fn missing_consent_consumes_draft_without_mutation() {
    let (_directory, unit, service, port) = fixture();
    let result = service
        .scan(Arc::new(|_: TemporaryStorageEvent| {}))
        .await
        .unwrap();
    let preview = service
        .prepare(&result.scan_id, &[result.items[0].options[0].id.clone()])
        .await
        .unwrap();
    assert!(service
        .execute(preview.id, TemporaryReviewConsent::default())
        .await
        .is_err());
    assert!(service.execute(preview.id, consent()).await.is_err());
    assert!(unit.exists());
    assert!(port.moves.lock().unwrap().is_empty());
}

#[cfg(unix)]
#[tokio::test]
async fn fresh_positive_use_blocks_even_explicit_unknown_consent() {
    let (_directory, unit, service, port) = fixture();
    let result = service
        .scan(Arc::new(|_: TemporaryStorageEvent| {}))
        .await
        .unwrap();
    let preview = service
        .prepare(&result.scan_id, &[result.items[0].options[0].id.clone()])
        .await
        .unwrap();
    *port.state.lock().unwrap() = TemporaryUsageState::InUse;
    let outcome = service.execute(preview.id, consent()).await.unwrap();
    assert_eq!(outcome.skipped_count, 1);
    assert_eq!(outcome.removed_count, 0);
    assert!(outcome.items[0].message.contains("using this"));
    assert!(unit.exists());
    assert!(port.moves.lock().unwrap().is_empty());
}

#[cfg(unix)]
#[tokio::test]
async fn duplicate_execution_cannot_replace_the_active_stop_signal() {
    let (_directory, unit, service, port) = fixture();
    let second = unit.parent().unwrap().join("second-unit");
    std::fs::create_dir(&second).unwrap();
    std::fs::write(second.join("payload"), LISTED).unwrap();
    let service = Arc::new(service);
    let inventory = service
        .scan(Arc::new(|_: TemporaryStorageEvent| {}))
        .await
        .unwrap();
    let selected = inventory
        .items
        .iter()
        .map(|item| item.options[0].id.clone())
        .collect::<Vec<_>>();
    let preview = service
        .prepare(&inventory.scan_id, &selected)
        .await
        .unwrap();
    let (entered, reached) = std::sync::mpsc::channel();
    let (release, resume) = std::sync::mpsc::channel();
    *port.pause_after_move.lock().unwrap() = Some((entered, resume));
    let worker_service = service.clone();
    let id = preview.id;
    let first = tokio::spawn(async move { worker_service.execute(id, consent()).await });
    tokio::task::spawn_blocking(move || reached.recv_timeout(Duration::from_secs(5)))
        .await
        .unwrap()
        .unwrap();
    let duplicate = service.execute(id, consent()).await.unwrap_err();
    assert!(duplicate.contains("already being deleted"));
    service.cancel_execution(id).unwrap();
    release.send(()).unwrap();
    let outcome = first.await.unwrap().unwrap();
    assert_eq!(outcome.removed_count, 1);
    assert_eq!(outcome.skipped_count, 1);
    assert_eq!(port.moves.lock().unwrap().len(), 1);
    assert!(service.active_executions.lock().unwrap().is_empty());
    assert!(!service.executions.request(&id.to_string()));
    let kept = outcome
        .items
        .iter()
        .find(|item| item.status != CleanStatus::Success)
        .unwrap();
    let kept_scope = inventory
        .items
        .iter()
        .flat_map(|item| &item.options)
        .find(|scope| scope.id == kept.item_id)
        .unwrap();
    assert!(Path::new(&kept_scope.path).join("payload").exists());
}

#[cfg(unix)]
#[test]
fn separate_hard_link_units_keep_distinct_operations_and_qualified_totals() {
    let (_directory, unit, service, port) = fixture();
    let first = unit.parent().unwrap().join("first-file");
    let second = unit.parent().unwrap().join("second-file");
    std::fs::write(&first, LISTED).unwrap();
    std::fs::hard_link(&first, &second).unwrap();
    let (observed, inventory) = scan_inventory(
        &service.environment,
        "links",
        &AtomicBool::new(false),
        port.as_ref(),
        &|_: TemporaryStorageEvent| {},
    );
    assert_eq!(observed.items.len(), 3);
    assert!(observed.physical_overlap);
    let links = observed
        .items
        .iter()
        .filter(|item| item.physical_overlap)
        .collect::<Vec<_>>();
    assert_eq!(links.len(), 2);
    let selected = links
        .iter()
        .map(|item| item.options[0].id.clone())
        .collect::<Vec<_>>();
    assert_eq!(selected_units(&inventory, &selected).unwrap().len(), 2);
}

#[cfg(unix)]
#[tokio::test]
async fn changes_during_final_probe_and_expired_inventory_keep_fixture() {
    let (_directory, unit, service, port) = fixture();
    let result = service
        .scan(Arc::new(|_: TemporaryStorageEvent| {}))
        .await
        .unwrap();
    let preview = service
        .prepare(&result.scan_id, &[result.items[0].options[0].id.clone()])
        .await
        .unwrap();
    port.change_during_probe.store(true, Ordering::SeqCst);
    let outcome = service.execute(preview.id, consent()).await.unwrap();
    assert_eq!(outcome.skipped_count, 1);
    assert!(outcome.items[0].message.contains("changed"));
    assert!(unit.exists());
    assert!(port.moves.lock().unwrap().is_empty());
    service
        .inventory
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .created_at = unix_timestamp().saturating_sub(INVENTORY_TTL + 1);
    assert!(service
        .prepare(&result.scan_id, &[result.items[0].options[0].id.clone()])
        .await
        .is_err());
}

#[cfg(unix)]
#[test]
fn root_child_overlap_forgery_cancellation_and_draft_expiry_refuse_authority() {
    let (_directory, unit_path, service, port) = fixture();
    let (_, mut inventory) = scan_inventory(
        &service.environment,
        "fixture",
        &AtomicBool::new(false),
        port.as_ref(),
        &|_: TemporaryStorageEvent| {},
    );
    let whole = inventory.units.values().next().unwrap().clone();
    let mut child = whole.clone();
    child.option.id = "child".into();
    child.snapshot.path = unit_path.join("target");
    inventory.units.insert(child.option.id.clone(), child);
    assert!(selected_units(&inventory, &[whole.option.id.clone(), "child".into()]).is_err());
    assert!(selected_units(&inventory, &[whole.option.id.clone(), "forged".into()]).is_err());
    let (cancelled, cancelled_inventory) = scan_inventory(
        &service.environment,
        "cancelled",
        &AtomicBool::new(true),
        port.as_ref(),
        &|_: TemporaryStorageEvent| {},
    );
    assert!(cancelled.cancelled && cancelled.partial);
    assert!(cancelled_inventory.units.is_empty());
    let id = uuid::Uuid::new_v4();
    let now = unix_timestamp();
    service
        .plans
        .insert(
            TemporaryReviewDraft {
                id,
                created_at: now.saturating_sub(301),
                units: vec![whole.clone()],
            },
            now,
        )
        .unwrap();
    assert!(service.plans.take_valid(id, now).is_err());
    let accepted = TemporaryReviewDraft {
        id,
        created_at: now,
        units: vec![whole],
    }
    .accept(consent())
    .unwrap();
    let outcome = execute_accepted(
        &service.environment,
        accepted,
        &AtomicBool::new(true),
        port.as_ref(),
        service.removal.as_ref(),
    );
    assert_eq!(outcome.skipped_count, 1);
    assert!(unit_path.exists());
}

#[tokio::test]
async fn unsupported_platform_returns_unavailable_not_successful_empty_support() {
    let environment = PlatformEnvironment::simulated(neati_platform::PathFlavor::Windows)
        .with_platform(PlatformKind::Windows);
    let service = TemporaryStorageService::new(
        Arc::new(environment),
        StorageOperationGate::default(),
        Arc::new(ExecutionBudgets::new()),
        Arc::new(neati_platform::MockRemovalBackend::new()),
    );
    let result = service
        .scan(Arc::new(|_: TemporaryStorageEvent| {}))
        .await
        .unwrap();
    assert!(!result.available);
    assert!(result.unavailable_reason.is_some());
    assert!(service
        .prepare(&result.scan_id, &["forged".into()])
        .await
        .is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn an_agent_session_is_offered_alone_and_only_after_a_quiet_day() {
    let (_directory, unit, service, _) = fixture();
    let root = unit.parent().unwrap();
    std::fs::write(root.join("note"), b"small").unwrap();
    let agent = root.join(format!(
        "claude-{}",
        service.environment.current_user_id().unwrap()
    ));
    let sessions = agent.join("s");
    let (old, live) = (sessions.join("111111111111"), sessions.join("222222222222"));
    for session in [&old, &live] {
        std::fs::create_dir_all(session).unwrap();
        std::fs::write(session.join("scratch"), LISTED).unwrap();
    }
    std::fs::create_dir(agent.join("shared")).unwrap();
    std::fs::write(agent.join("shared/tool"), LISTED).unwrap();
    let inventory = service
        .scan(Arc::new(|_: TemporaryStorageEvent| {}))
        .await
        .unwrap();
    let item = |path: &Path| {
        inventory
            .items
            .iter()
            .find(|item| Path::new(&item.path) == path)
            .unwrap_or_else(|| panic!("{} is listed", path.display()))
    };
    // Just written, so both sessions may still be open.
    for session in [&old, &live] {
        assert_eq!(item(session).agent.as_deref(), Some("Claude Code"));
        assert!(!item(session).selected_by_default);
        let refusal = item(session).options[0].blocked_reason.clone().unwrap();
        assert!(refusal.contains("last day"), "{refusal}");
        assert!(service
            .prepare(&inventory.scan_id, &[item(session).options[0].id.clone()])
            .await
            .is_err());
    }
    let shared = item(&agent.join("shared"));
    assert_eq!(shared.agent, None);
    assert!(shared.options[0].blocked_reason.is_some());
    assert!(inventory
        .items
        .iter()
        .all(|item| Path::new(&item.path) != agent));
    // The small file is counted with its bytes instead of listed.
    assert_eq!(inventory.small_items, 1);
    assert!(inventory.observed_allocated_bytes >= inventory.small_bytes);
}
