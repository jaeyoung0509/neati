//! Dedicated explicit temporary review. Its private drafts cannot authorize
//! ordinary cleanup, Developer Artifacts, arbitrary paths or permission changes.
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::progress::TemporaryStorageSink;
use super::{CancellationRegistry, OneShotPlan, PlanLifecycle, PlanStore};
use crate::execution_budget::ExecutionBudgets;
use crate::models::{
    DeveloperArtifactKind, PlatformKind, RemovalItemResult, RemovalResult, ReviewedFileIdentity,
};
use crate::operation_gate::StorageOperationGate;
use neati_core::application::dto::temporary_storage::*;
use neati_core::domain::storage::{
    require_temporary_consent, TemporaryRemovalMode, TemporaryReviewConsent, TemporaryUsageState,
};
use neati_platform::temporary_storage::{self as native, TemporaryUnitSnapshot};
use neati_platform::{unix_timestamp, PlatformEnvironment};

mod scan;
#[cfg(test)]
mod tests;
use scan::scan_inventory;

const INVENTORY_TTL: u64 = 900;
const SCAN_BUDGET: Duration = Duration::from_secs(90);
const REVIEW_WORK_BUDGET: Duration = Duration::from_secs(90);

struct ExecutionAdmission {
    id: uuid::Uuid,
    active: Arc<Mutex<HashSet<uuid::Uuid>>>,
    signals: Arc<CancellationRegistry>,
    cancel: Arc<AtomicBool>,
}
impl Drop for ExecutionAdmission {
    fn drop(&mut self) {
        self.signals.remove(&self.id.to_string());
        self.active
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&self.id);
    }
}

#[derive(Clone)]
struct GeneratedContext {
    project: PathBuf,
    project_identity: ReviewedFileIdentity,
    kind: DeveloperArtifactKind,
    markers: Vec<(PathBuf, ReviewedFileIdentity)>,
}

#[derive(Clone)]
struct ReviewedUnit {
    snapshot: TemporaryUnitSnapshot,
    option: TemporaryRemovalOption,
    usage: TemporaryUsageObservation,
    generated: Option<GeneratedContext>,
}

struct Inventory {
    scan_id: String,
    created_at: u64,
    inserted_at: Instant,
    cancelled: bool,
    units: HashMap<String, ReviewedUnit>,
}

/// A draft is not mutation authority. Execution consumes it once and creates
/// `AcceptedTemporaryPlan` only after validating the exact preview's consent.
struct TemporaryReviewDraft {
    id: uuid::Uuid,
    created_at: u64,
    units: Vec<ReviewedUnit>,
}
struct AcceptedTemporaryPlan {
    units: Vec<ReviewedUnit>,
    accept_unknown_usage: bool,
}
impl TemporaryReviewDraft {
    fn accept(self, consent: TemporaryReviewConsent) -> Result<AcceptedTemporaryPlan, String> {
        require_temporary_consent(
            consent,
            self.units
                .iter()
                .any(|unit| unit.usage.state == TemporaryUsageState::UnableToDetermine),
            self.units
                .iter()
                .any(|unit| unit.option.mode == TemporaryRemovalMode::WholeFolder),
        )
        .map_err(str::to_string)?;
        Ok(AcceptedTemporaryPlan {
            units: self.units,
            accept_unknown_usage: consent.accept_unknown_usage,
        })
    }
}
impl OneShotPlan for TemporaryReviewDraft {
    fn plan_id(&self) -> uuid::Uuid {
        self.id
    }
    fn created_at(&self) -> u64 {
        self.created_at
    }
}

trait TemporaryUsePort: Send + Sync {
    fn observe(
        &self,
        environment: &PlatformEnvironment,
        path: &std::path::Path,
    ) -> TemporaryUsageObservation;
    /// Scan-time verdicts only; review and removal ask per unit again.
    fn observe_many(
        &self,
        environment: &PlatformEnvironment,
        paths: &[PathBuf],
        _cancel: &AtomicBool,
    ) -> Vec<TemporaryUsageObservation> {
        paths
            .iter()
            .map(|path| self.observe(environment, path))
            .collect()
    }
    fn remove_unit(
        &self,
        environment: &PlatformEnvironment,
        reviewed: &TemporaryUnitSnapshot,
        accept_unknown: bool,
        final_owner_scope: Option<&std::path::Path>,
        removal: &dyn neati_platform::RemovalBackend,
    ) -> Result<(), String>;
}
struct NativeTemporaryUse;
impl TemporaryUsePort for NativeTemporaryUse {
    fn observe(
        &self,
        environment: &PlatformEnvironment,
        path: &std::path::Path,
    ) -> TemporaryUsageObservation {
        native::observe_temporary_use(environment, path)
    }
    fn observe_many(
        &self,
        environment: &PlatformEnvironment,
        paths: &[PathBuf],
        cancel: &AtomicBool,
    ) -> Vec<TemporaryUsageObservation> {
        native::observe_temporary_use_batch(environment, paths, cancel)
    }
    fn remove_unit(
        &self,
        environment: &PlatformEnvironment,
        reviewed: &TemporaryUnitSnapshot,
        accept_unknown: bool,
        final_owner_scope: Option<&std::path::Path>,
        removal: &dyn neati_platform::RemovalBackend,
    ) -> Result<(), String> {
        native::remove_reviewed_unit(
            environment,
            reviewed,
            accept_unknown,
            final_owner_scope,
            removal,
        )
    }
}

pub(crate) struct TemporaryStorageService {
    environment: Arc<PlatformEnvironment>,
    gate: StorageOperationGate,
    budgets: Arc<ExecutionBudgets>,
    removal: Arc<dyn neati_platform::RemovalBackend>,
    use_port: Arc<dyn TemporaryUsePort>,
    inventory: Arc<Mutex<Option<Inventory>>>,
    plans: Arc<PlanStore<TemporaryReviewDraft>>,
    scans: Arc<CancellationRegistry>,
    executions: Arc<CancellationRegistry>,
    active_executions: Arc<Mutex<HashSet<uuid::Uuid>>>,
    generation: Arc<AtomicU64>,
}

impl TemporaryStorageService {
    pub(crate) fn new(
        environment: Arc<PlatformEnvironment>,
        gate: StorageOperationGate,
        budgets: Arc<ExecutionBudgets>,
        removal: Arc<dyn neati_platform::RemovalBackend>,
    ) -> Self {
        Self {
            environment,
            gate,
            budgets,
            removal,
            use_port: Arc::new(NativeTemporaryUse),
            inventory: Arc::new(Mutex::new(None)),
            plans: Arc::new(PlanStore::new(PlanLifecycle::trash())),
            scans: Arc::new(CancellationRegistry::for_scans()),
            executions: Arc::new(CancellationRegistry::for_scans()),
            active_executions: Arc::new(Mutex::new(HashSet::new())),
            generation: Arc::new(AtomicU64::new(0)),
        }
    }

    pub(crate) async fn scan(
        &self,
        sink: Arc<dyn TemporaryStorageSink>,
    ) -> Result<TemporaryStorageInventory, String> {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.scans.request_all();
        *self.inventory.lock().unwrap_or_else(|p| p.into_inner()) = None;
        let permit = self.budgets.acquire_storage_read().await?;
        let scan_id = uuid::Uuid::new_v4().to_string();
        let cancel = Arc::new(AtomicBool::new(false));
        self.scans.register(scan_id.clone(), cancel.clone());
        sink.emit(TemporaryStorageEvent::Started {
            scan_id: scan_id.clone(),
        });
        let environment = self.environment.clone();
        let gate = self.gate.clone();
        let inventory_store = self.inventory.clone();
        let use_port = self.use_port.clone();
        let generations = self.generation.clone();
        let worker_id = scan_id.clone();
        let outcome = crate::blocking::run_blocking(
            move || {
                let _permit = permit;
                gate.run_read(|| {
                    let (result, inventory) = scan_inventory(
                        &environment,
                        &worker_id,
                        &cancel,
                        use_port.as_ref(),
                        sink.as_ref(),
                    );
                    if generations.load(Ordering::SeqCst) != generation {
                        return Err("A newer scan replaced this one.".into());
                    }
                    *inventory_store.lock().unwrap_or_else(|p| p.into_inner()) = Some(inventory);
                    sink.emit(TemporaryStorageEvent::Finished {
                        inventory: result.clone(),
                    });
                    Ok(result)
                })
            },
            "Temporary storage scan worker panicked",
        )
        .await;
        self.scans.remove(&scan_id);
        outcome
    }

    pub(crate) fn cancel_scan(&self, scan_id: &str) -> Result<(), String> {
        if self.scans.request(scan_id) {
            Ok(())
        } else {
            Err("This scan has already ended.".into())
        }
    }

    pub(crate) async fn prepare(
        &self,
        scan_id: &str,
        selected_ids: &[String],
    ) -> Result<TemporaryReviewPreview, String> {
        let units = {
            let inventory = self.inventory.lock().unwrap_or_else(|p| p.into_inner());
            let inventory = inventory
                .as_ref()
                .filter(|inventory| {
                    inventory.scan_id == scan_id
                        && !inventory.cancelled
                        && inventory.inserted_at.elapsed() < Duration::from_secs(INVENTORY_TTL)
                        && neati_core::domain::is_within_window(
                            inventory.created_at,
                            unix_timestamp(),
                            INVENTORY_TTL,
                        )
                })
                .ok_or("This list is out of date. Scan again.")?;
            selected_units(inventory, selected_ids)?
        };
        let environment = self.environment.clone();
        let gate = self.gate.clone();
        let use_port = self.use_port.clone();
        let permit = self.budgets.acquire_storage_read().await?;
        let units = crate::blocking::run_blocking(
            move || {
                let _permit = permit;
                gate.run_read(|| {
                    let started = Instant::now();
                    units
                        .into_iter()
                        .map(|mut unit| {
                            if started.elapsed() >= REVIEW_WORK_BUDGET {
                                return Err(
                                    "Checking these took too long. Choose fewer and try again."
                                        .into(),
                                );
                            }
                            validate_unit(&environment, &unit, &AtomicBool::new(false))?;
                            unit.usage = use_port.observe(&environment, usage_scope(&unit));
                            require_usage(&unit, true)?;
                            validate_unit(&environment, &unit, &AtomicBool::new(false))?;
                            Ok(unit)
                        })
                        .collect::<Result<Vec<_>, String>>()
                })
            },
            "Temporary review planning worker panicked",
        )
        .await?;
        let now = unix_timestamp();
        let preview = TemporaryReviewPreview {
            id: uuid::Uuid::new_v4(),
            selected: units.iter().map(|unit| unit.option.clone()).collect(),
            known_allocated_bytes: units
                .iter()
                .filter_map(|unit| unit.option.allocated_bytes)
                .fold(0u64, u64::saturating_add),
            unknown_estimates: units
                .iter()
                .filter(|unit| unit.option.allocated_bytes.is_none() || unit.option.partial)
                .count(),
            has_unknown_usage: units
                .iter()
                .any(|unit| unit.usage.state == TemporaryUsageState::UnableToDetermine),
            has_whole_folders: units
                .iter()
                .any(|unit| unit.option.mode == TemporaryRemovalMode::WholeFolder),
            expires_at: now.saturating_add(self.plans.ttl_seconds()),
            warnings: vec![
                "These are deleted permanently and cannot be restored from Trash.".into(),
            ],
        };
        self.plans
            .insert(
                TemporaryReviewDraft {
                    id: preview.id,
                    created_at: now,
                    units,
                },
                now,
            )
            .map_err(|e| e.to_string())?;
        Ok(preview)
    }

    pub(crate) async fn execute(
        &self,
        id: uuid::Uuid,
        consent: TemporaryReviewConsent,
    ) -> Result<RemovalResult, String> {
        let admission = self.admit_execution(id)?;
        let permit = self.budgets.acquire_storage_read().await?;
        let plans = self.plans.clone();
        let environment = self.environment.clone();
        let gate = self.gate.clone();
        let removal = self.removal.clone();
        let use_port = self.use_port.clone();
        let cancel = admission.cancel.clone();
        let outcome = crate::blocking::run_blocking(
            move || {
                let _permit = permit;
                // The worker owns admission even if its waiting future drops.
                // A duplicate cannot replace this operation's Stop signal.
                let _admission = admission;
                gate.run_write(|| {
                    // Check expiration after waiting for the write gate, consume
                    // on every outcome, and bind consent to this exact draft.
                    let draft = plans
                        .take_valid(id, unix_timestamp())
                        .map_err(|e| e.to_string())?;
                    let accepted = draft.accept(consent)?;
                    Ok(execute_accepted(
                        &environment,
                        accepted,
                        &cancel,
                        use_port.as_ref(),
                        removal.as_ref(),
                    ))
                })
            },
            "Temporary review execution worker panicked",
        )
        .await;
        outcome
    }

    fn admit_execution(&self, id: uuid::Uuid) -> Result<ExecutionAdmission, String> {
        let mut active = self
            .active_executions
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if active.contains(&id) {
            return Err("This is already being deleted.".into());
        }
        if active.len() >= super::cancellation::DEFAULT_MAX_ACTIVE_CANCELLATIONS {
            return Err("Too many deletions are waiting. Try again in a moment.".into());
        }
        active.insert(id);
        let cancel = Arc::new(AtomicBool::new(false));
        self.executions.register(id.to_string(), cancel.clone());
        Ok(ExecutionAdmission {
            id,
            active: self.active_executions.clone(),
            signals: self.executions.clone(),
            cancel,
        })
    }

    pub(crate) fn cancel_execution(&self, id: uuid::Uuid) -> Result<(), String> {
        if self.executions.request(&id.to_string()) {
            let _ = self.plans.take_valid(id, unix_timestamp());
            return Ok(());
        }
        // Cancel also consumes a prepared draft or an execution still queued
        // for a budget. There is no dormant authority after a dismissed review.
        self.plans
            .take_valid(id, unix_timestamp())
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

fn selected_units(inventory: &Inventory, ids: &[String]) -> Result<Vec<ReviewedUnit>, String> {
    if ids.is_empty() || ids.len() > native::MAX_TEMPORARY_UNITS {
        return Err("Choose the folders to delete first.".into());
    }
    let mut seen = HashSet::new();
    let mut units: Vec<ReviewedUnit> = vec![];
    for id in ids {
        if !seen.insert(id) {
            continue;
        }
        let unit = inventory
            .units
            .get(id)
            .ok_or("The list changed. Scan again.")?;
        if let Some(reason) = &unit.option.blocked_reason {
            return Err(reason.clone());
        }
        if units.iter().any(|other| {
            unit.snapshot.path.starts_with(&other.snapshot.path)
                || other.snapshot.path.starts_with(&unit.snapshot.path)
        }) {
            return Err("Choose either the whole folder or only its build output.".into());
        }
        units.push(unit.clone());
    }
    Ok(units)
}

fn usage_scope(unit: &ReviewedUnit) -> &std::path::Path {
    unit.generated
        .as_ref()
        .map_or(unit.snapshot.path.as_path(), |generated| {
            generated.project.as_path()
        })
}

fn require_usage(unit: &ReviewedUnit, accept_unknown: bool) -> Result<(), String> {
    match unit.usage.state {
        TemporaryUsageState::InUse => {
            Err("A program is using this. Close it, then scan again.".into())
        }
        TemporaryUsageState::UnableToDetermine if unit.generated.is_some() || !accept_unknown => {
            Err("neati could not tell whether this is in use. Scan again.".into())
        }
        _ => Ok(()),
    }
}

fn validate_unit(
    environment: &PlatformEnvironment,
    unit: &ReviewedUnit,
    cancel: &AtomicBool,
) -> Result<(), String> {
    native::recheck_temporary_unit(environment, &unit.snapshot, cancel)?;
    if let Some(context) = &unit.generated {
        let project_identity = crate::large_files::identity_from_path(&context.project)
            .ok_or("The project around this changed")?;
        if !project_identity.same_entity(&context.project_identity) {
            return Err("The project around this changed.".into());
        }
        let (kind, markers) = crate::developer_artifacts::temporary_generated_evidence(
            &context.project,
            &unit.snapshot.path,
        )
        .ok_or("This no longer looks like build output")?;
        if kind != context.kind
            || markers.len() != context.markers.len()
            || context.markers.iter().any(|(path, identity)| {
                !markers.contains(path)
                    || crate::large_files::identity_from_path(path).as_ref() != Some(identity)
            })
        {
            return Err("The project around this changed. Scan again.".into());
        }
        let ownership = neati_platform::artifact_ownership::probe_artifact_ownership(
            environment,
            &context.project,
            &unit.snapshot.path,
            cancel,
        );
        if !ownership.allows_cleanup() {
            return Err(ownership
                .refusal_message()
                .unwrap_or("neati could not confirm this is build output")
                .into());
        }
        native::recheck_temporary_unit(environment, &unit.snapshot, cancel)?;
    }
    Ok(())
}

fn execute_accepted(
    environment: &PlatformEnvironment,
    plan: AcceptedTemporaryPlan,
    cancel: &AtomicBool,
    use_port: &dyn TemporaryUsePort,
    removal: &dyn neati_platform::RemovalBackend,
) -> RemovalResult {
    let started = Instant::now();
    let mut result = RemovalResult {
        removed_count: 0,
        failed_count: 0,
        skipped_count: 0,
        removed_allocated_size: 0,
        items: vec![],
        size_is_lower_bound: false,
    };
    for mut unit in plan.units {
        let ready = (|| -> Result<(), String> {
            if started.elapsed() >= REVIEW_WORK_BUDGET {
                return Err(
                    "Deleting took too long, so this was kept. Scan again for the rest.".into(),
                );
            }
            if cancel.load(Ordering::SeqCst) {
                return Err("You stopped before this, so it was kept.".into());
            }
            validate_unit(environment, &unit, cancel)?;
            unit.usage = use_port.observe(environment, usage_scope(&unit));
            require_usage(&unit, plan.accept_unknown_usage)?;
            validate_unit(environment, &unit, cancel)?;
            if cancel.load(Ordering::SeqCst) {
                return Err("You stopped before this, so it was kept.".into());
            }
            Ok(())
        })();
        let attempted = ready.is_ok();
        let outcome = ready.and_then(|_| {
            use_port.remove_unit(
                environment,
                &unit.snapshot,
                plan.accept_unknown_usage && unit.generated.is_none(),
                unit.generated
                    .as_ref()
                    .map(|generated| generated.project.as_path()),
                removal,
            )
        });
        match outcome {
            Ok(()) => {
                result.removed_count += 1;
                result.removed_allocated_size = result
                    .removed_allocated_size
                    .saturating_add(unit.option.allocated_bytes.unwrap_or(0));
                result.size_is_lower_bound |= unit.option.partial;
                result.items.push(RemovalItemResult {
                    item_id: unit.option.id,
                    success: true,
                    message: format!("Deleted {}.", unit.option.path),
                });
            }
            Err(message) => {
                if attempted {
                    result.failed_count += 1;
                } else {
                    result.skipped_count += 1;
                }
                result.items.push(RemovalItemResult {
                    item_id: unit.option.id,
                    success: false,
                    message,
                });
            }
        }
    }
    result
}
