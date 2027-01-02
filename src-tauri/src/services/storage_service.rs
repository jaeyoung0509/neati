//! Application service for the reviewed storage-management workflows.
//!
//! Large Files, Developer Artifact Review, and App Uninstaller share one
//! lifecycle shape: the backend produces a bounded inventory, the user reviews
//! opaque IDs from it, the backend captures a private one-shot removal plan, and
//! execution revalidates every target before it moves. That lifecycle lives
//! here, not in the command handlers.
//!
//! The service owns what the issue that introduced it named as application
//! invariants:
//!
//! * the storage operation gate and the execution budgets, so a handler never
//!   decides when a mutation may start;
//! * the ephemeral inventories, the cancellation registries, the reviewed
//!   workspace registry, and the shared one-shot plan store, so no caller can
//!   read or edit that state directly;
//! * the Trash executor, so the OS Trash adapter stays unreachable from every
//!   other module.
//!
//! The command layer keeps the Tauri `Channel` and the capability-free calling
//! convention; the `Channel` is only an outer progress adapter.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use neati_platform::{unix_timestamp, PlatformEnvironment};

use super::cancellation::CancellationRegistry;
use super::plan_store::{PlanLifecycle, PlanStore};
use super::progress::{DeveloperArtifactScanSink, LargeFileScanSink};
use super::project_scans::ProjectScans;
use crate::applications::{AppInspectionRecord, AppInventory, ApplicationScanner};
use crate::developer_artifacts::{
    result_from_inventory, DeveloperArtifactScanner, DeveloperWorkspaceRecord, FolderAccess,
};
use crate::execution_budget::ExecutionBudgets;
use crate::large_files::{LargeFileInventory, LargeFileScanner};
use crate::models::{
    AppLeftoverInventory, AppUninstallInspection, CapabilityAccess, DeveloperArtifactScanEvent,
    DeveloperArtifactScanResult, DeveloperWorkspace, DeveloperWorkspaceRestore,
    DeveloperWorkspaceSuggestion, InstalledAppInventory, LargeFileScanEvent, LargeFileScanRequest,
    LargeFileScanResult, PlatformCapabilitiesProvider, PlatformFeature, RemovalPlanPreview,
    RemovalResult,
};
use crate::operation_gate::StorageOperationGate;
use crate::removal_manager::{RemovalExecutor, RemovalPlan, RemovalPlanner};

const INVENTORY_TTL_SECS: u64 = 15 * 60;

/// The reviewed-storage workflows' ephemeral state.
///
/// Private to this module: the service is the only reader and writer, so a
/// handler cannot inspect an inventory, expire a plan, or edit a cancellation
/// registry behind the lifecycle.
struct StorageWorkflowState {
    large_file_inventory: Mutex<Option<LargeFileInventory>>,
    large_file_cancel: CancellationRegistry,
    project_scans: ProjectScans,
    developer_artifact_cancel: CancellationRegistry,
    app_inventory: Mutex<Option<AppInventory>>,
    app_inspection: Mutex<Option<AppInspectionRecord>>,
    /// Reviewed removal plans, bounded and expiring exactly like cleanup plans.
    removal_plans: PlanStore<RemovalPlan>,
    workspaces: Mutex<HashMap<String, DeveloperWorkspaceRecord>>,
}

impl Default for StorageWorkflowState {
    fn default() -> Self {
        Self {
            large_file_inventory: Mutex::new(None),
            large_file_cancel: CancellationRegistry::for_scans(),
            project_scans: ProjectScans::default(),
            developer_artifact_cancel: CancellationRegistry::for_scans(),
            app_inventory: Mutex::new(None),
            app_inspection: Mutex::new(None),
            removal_plans: PlanStore::new(PlanLifecycle::trash()),
            workspaces: Mutex::new(HashMap::new()),
        }
    }
}

impl StorageWorkflowState {
    /// Cached per-project artifact sizes for the project views.
    fn cached_developer_artifact_sizes(&self) -> HashMap<PathBuf, u64> {
        let mut sizes = HashMap::new();
        if let Some(inventory) = self.project_scans.find(|_| true) {
            for record in inventory.records.values() {
                if inventory.records.values().any(|parent| {
                    parent.path != record.path && record.path.starts_with(&parent.path)
                }) {
                    continue;
                }
                let total = sizes.entry(record.project_root.clone()).or_insert(0u64);
                *total = total.saturating_add(record.artifact.allocated_bytes);
            }
        }
        sizes
    }

    /// Stores a reviewed Trash plan under the shared bounded lifecycle.
    ///
    /// The store owns TTL, capacity, and eviction, so this workflow cannot
    /// drift from the cleanup plan lifecycle by editing a map directly.
    fn store_plan(&self, plan: RemovalPlan) -> Result<(), String> {
        self.removal_plans
            .insert(plan, unix_timestamp())
            .map_err(|error| error.to_string())
    }
}

/// Application service owning every reviewed storage-management workflow.
pub struct StorageService {
    state: Arc<StorageWorkflowState>,
    operation_gate: StorageOperationGate,
    budgets: Arc<ExecutionBudgets>,
    environment: Arc<PlatformEnvironment>,
    removal_executor: Arc<RemovalExecutor>,
    system_actions: Arc<dyn neati_platform::SystemActionProvider>,
    pub(super) platform_capabilities: Arc<dyn PlatformCapabilitiesProvider>,
    temporary_review: Option<Arc<super::temporary_storage::TemporaryStorageService>>,
    settings: Option<Arc<super::SettingsAuthority>>,
    pub(super) quit_dependencies: Option<super::cleanup_quit::QuitDependencies>,
}

impl StorageService {
    pub fn new(
        operation_gate: StorageOperationGate,
        budgets: Arc<ExecutionBudgets>,
        environment: Arc<PlatformEnvironment>,
        removal_executor: Arc<RemovalExecutor>,
        system_actions: Arc<dyn neati_platform::SystemActionProvider>,
        platform_capabilities: Arc<dyn PlatformCapabilitiesProvider>,
    ) -> Self {
        Self {
            state: Arc::new(StorageWorkflowState::default()),
            operation_gate,
            budgets,
            environment,
            removal_executor,
            system_actions,
            platform_capabilities,
            temporary_review: None,
            settings: None,
            quit_dependencies: None,
        }
    }

    /// Lets the Apps page ask a running app to quit first (#604).
    pub(crate) fn with_quit_dependencies(
        mut self,
        sampler: Arc<crate::metrics::memory::MemorySampler>,
        leases: Arc<Mutex<crate::metrics::memory_termination::MemoryTerminationStore>>,
    ) -> Self {
        self.quit_dependencies = Some(super::cleanup_quit::QuitDependencies { sampler, leases });
        self
    }

    /// Lets the project review read the folders saved in settings (#486).
    pub fn with_settings(mut self, settings: Arc<super::SettingsAuthority>) -> Self {
        self.settings = Some(settings);
        self
    }

    /// The person's cleanup rules (#504); defaults when no settings are wired.
    fn cleanup_rules(&self) -> Result<crate::models::CleanupRules, String> {
        rules_in_force(self.settings.as_deref())
    }

    fn saved_project_folders(&self) -> Result<Vec<String>, String> {
        match &self.settings {
            Some(settings) => Ok(settings.snapshot()?.project_folders),
            None => Ok(Vec::new()),
        }
    }

    pub fn with_temporary_review(
        mut self,
        removal: Arc<dyn neati_platform::RemovalBackend>,
    ) -> Self {
        self.temporary_review = Some(Arc::new(
            super::temporary_storage::TemporaryStorageService::new(
                self.environment.clone(),
                self.operation_gate.clone(),
                self.budgets.clone(),
                removal,
            ),
        ));
        self
    }

    fn temporary_service(
        &self,
    ) -> Result<&super::temporary_storage::TemporaryStorageService, String> {
        self.temporary_review
            .as_deref()
            .ok_or_else(|| "Temporary review is unavailable in this composition.".into())
    }

    pub async fn scan_temporary_storage(
        &self,
        sink: Arc<dyn super::progress::TemporaryStorageSink>,
    ) -> Result<crate::models::TemporaryStorageInventory, String> {
        self.temporary_service()?.scan(sink).await
    }
    pub fn cancel_temporary_storage_scan(&self, scan_id: &str) -> Result<(), String> {
        self.temporary_service()?.cancel_scan(scan_id)
    }
    pub async fn prepare_temporary_storage_review(
        &self,
        scan_id: &str,
        selected_ids: &[String],
    ) -> Result<crate::models::TemporaryReviewPreview, String> {
        self.temporary_service()?
            .prepare(scan_id, selected_ids)
            .await
    }
    pub async fn execute_temporary_storage_review(
        &self,
        id: uuid::Uuid,
        consent: crate::models::TemporaryReviewConsent,
    ) -> Result<RemovalResult, String> {
        self.temporary_service()?.execute(id, consent).await
    }
    pub fn cancel_temporary_storage_review(&self, id: uuid::Uuid) -> Result<(), String> {
        self.temporary_service()?.cancel_execution(id)
    }

    /// Per-project measured artifact sizes for the project views.
    ///
    /// A read of cached inventory state, not a new scan: the caller gets the
    /// sizes the last completed inventory measured.
    pub fn cached_developer_artifact_sizes(&self) -> HashMap<PathBuf, u64> {
        self.state.cached_developer_artifact_sizes()
    }

    /// Scans the approved user-content roots for large files.
    ///
    /// The worker acquires the storage read gate and a storage-read budget
    /// permit itself, so the caller never decides when the scan may run.
    pub async fn scan_large_files(
        &self,
        request: LargeFileScanRequest,
        progress: Arc<dyn LargeFileScanSink>,
    ) -> Result<LargeFileScanResult, String> {
        self.platform_capabilities
            .capabilities()
            .require(PlatformFeature::LargeFiles, CapabilityAccess::Inspect)
            .map_err(|error| error.to_string())?;

        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_for_worker = cancel.clone();
        let operation_gate = self.operation_gate.clone();
        let environment = self.environment.clone();
        let worker_state = self.state.clone();
        let permit = self.budgets.acquire_storage_read().await?;

        crate::blocking::run_blocking(
            move || {
                let _permit = permit;
                operation_gate.run_read(|| {
                    let mut emitted_result: Option<LargeFileScanResult> = None;
                    let mut active_scan_id: Option<String> = None;
                    let cancel_for_event = cancel.clone();
                    let inventory_result = LargeFileScanner::scan(
                        &environment,
                        &request,
                        cancel_for_worker,
                        |event| {
                            if let LargeFileScanEvent::Started { scan_id } = &event {
                                active_scan_id = Some(scan_id.clone());
                                worker_state.register_large_file_cancel(
                                    scan_id.clone(),
                                    cancel_for_event.clone(),
                                );
                            }
                            if let LargeFileScanEvent::Finished { result } = &event {
                                emitted_result = Some(result.clone());
                            }
                            progress.emit(event);
                        },
                    );
                    if let Some(scan_id) = active_scan_id.as_deref() {
                        worker_state.remove_large_file_cancel(scan_id);
                    }
                    let inventory = inventory_result?;
                    let result = emitted_result.unwrap_or_else(|| {
                        let mut items = inventory
                            .records
                            .values()
                            .map(|record| record.item.clone())
                            .collect::<Vec<_>>();
                        items.sort_by(|left, right| {
                            right
                                .allocated_size
                                .cmp(&left.allocated_size)
                                .then_with(|| right.logical_size.cmp(&left.logical_size))
                                .then_with(|| left.name.cmp(&right.name))
                        });
                        LargeFileScanResult {
                            scan_id: inventory.scan_id.clone(),
                            items,
                            entries_scanned: inventory.entries_scanned,
                            skipped_entries: inventory.skipped_entries,
                            cancelled: true,
                            truncated: inventory.truncated,
                        }
                    });
                    *worker_state
                        .large_file_inventory
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(inventory);
                    Ok::<_, String>(result)
                })
            },
            "Large-file scan worker panicked",
        )
        .await
    }

    /// Asks a running large-file scan to stop.
    pub fn cancel_large_file_scan(&self, scan_id: &str) -> Result<(), String> {
        let cancel = self
            .state
            .large_file_cancel_signal(scan_id)
            .ok_or_else(|| "Large-file scan is no longer running".to_string())?;
        cancel.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Reveals a scanned large file in the platform file manager.
    ///
    /// The caller submits only the item id: the path is resolved from the
    /// backend-owned inventory, so the interface never reassembles a path from
    /// display fields and a stale id cannot point at a path the scan did not
    /// review.
    pub async fn reveal_large_file(&self, item_id: &str) -> Result<(), String> {
        self.platform_capabilities
            .capabilities()
            .require(PlatformFeature::SystemActions, CapabilityAccess::Inspect)
            .map_err(|error| error.to_string())?;

        let inventory = self
            .state
            .large_file_inventory
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
            .filter(|inventory| {
                neati_core::domain::is_within_window(
                    inventory.created_at,
                    unix_timestamp(),
                    INVENTORY_TTL_SECS,
                )
            })
            .ok_or_else(|| "Large-file inventory expired. Scan again.".to_string())?;

        let path = inventory
            .records
            .get(item_id)
            .ok_or_else(|| "That item is no longer part of the current scan.".to_string())?
            .path
            .clone();

        if !crate::large_files::is_allowed_large_file_path(&self.environment, &path) {
            return Err("That path is no longer inside an approved folder.".to_string());
        }

        let actions = self.system_actions.clone();
        crate::blocking::run_blocking(
            move || actions.reveal_path(&path),
            "File manager worker panicked",
        )
        .await
    }

    /// Builds a one-shot removal plan from reviewed large-file IDs.
    pub fn prepare_large_file_removal(
        &self,
        scan_id: &str,
        selected_item_ids: &[String],
    ) -> Result<RemovalPlanPreview, String> {
        self.platform_capabilities
            .capabilities()
            .require(PlatformFeature::LargeFiles, CapabilityAccess::Mutate)
            .map_err(|error| error.to_string())?;

        let inventory = self
            .state
            .large_file_inventory
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
            .filter(|inventory| inventory.scan_id == scan_id)
            .filter(|inventory| {
                neati_core::domain::is_within_window(
                    inventory.created_at,
                    unix_timestamp(),
                    INVENTORY_TTL_SECS,
                )
            })
            .ok_or_else(|| "Large-file inventory expired. Scan again.".to_string())?;

        self.store_reviewed_plan(RemovalPlanner::from_large_files(
            &inventory,
            selected_item_ids,
        )?)
    }

    /// Opens the native folder picker and registers the chosen workspace.
    pub async fn pick_developer_workspace(&self) -> Result<Option<DeveloperWorkspace>, String> {
        let environment = self.environment.clone();
        let worker_state = self.state.clone();
        let picked = crate::blocking::run_blocking(
            move || {
                crate::developer_artifacts::pick_workspace(&environment, &worker_state.workspaces)
            },
            "Developer workspace picker worker panicked",
        )
        .await?;
        if let Some(workspace) = &picked {
            self.remember_choice(workspace);
        }
        Ok(picked)
    }

    /// Registers the saved project folders again, validating each (#486).
    pub async fn restore_developer_workspaces(&self) -> Result<DeveloperWorkspaceRestore, String> {
        let saved = self.saved_project_folders()?;
        let environment = self.environment.clone();
        let worker_state = self.state.clone();
        crate::blocking::run_blocking(
            move || {
                Ok(crate::developer_artifacts::restore_workspaces(
                    &environment,
                    &saved,
                    &worker_state.workspaces,
                ))
            },
            "Developer workspace restore worker panicked",
        )
        .await
    }

    /// Likely project folders that are not saved yet. Hints only.
    pub async fn suggest_developer_workspaces(
        &self,
    ) -> Result<Vec<DeveloperWorkspaceSuggestion>, String> {
        let saved = self.saved_project_folders()?;
        let environment = self.environment.clone();
        crate::blocking::run_blocking(
            move || {
                // Folders recent agent sessions worked in (#506): only their
                // recorded working directories are read.
                let sessions = crate::agent_sessions::recent_working_directories(&environment);
                Ok(crate::developer_artifacts::suggest_workspaces(
                    &environment,
                    &saved,
                    &sessions,
                ))
            },
            "Developer workspace suggestion worker panicked",
        )
        .await
    }

    /// Registers a folder the person accepted from the current suggestions.
    pub async fn add_suggested_developer_workspace(
        &self,
        path: String,
    ) -> Result<DeveloperWorkspace, String> {
        let saved = self.saved_project_folders()?;
        let environment = self.environment.clone();
        let worker_state = self.state.clone();
        let workspace = crate::blocking::run_blocking(
            move || {
                let sessions = crate::agent_sessions::recent_working_directories(&environment);
                crate::developer_artifacts::register_suggested_workspace(
                    &environment,
                    &path,
                    &saved,
                    &sessions,
                    &worker_state.workspaces,
                )
            },
            "Developer workspace suggestion worker panicked",
        )
        .await?;
        self.remember_choice(&workspace);
        Ok(workspace)
    }

    /// Lets the settings keep a folder the person chose here.
    fn remember_choice(&self, workspace: &DeveloperWorkspace) {
        if let Some(settings) = &self.settings {
            settings.chose_folder(&workspace.path);
        }
    }

    /// Registers the canonical current-user home as a review scope.
    pub async fn register_developer_home_workspace(&self) -> Result<DeveloperWorkspace, String> {
        let environment = self.environment.clone();
        let worker_state = self.state.clone();
        crate::blocking::run_blocking(
            move || {
                crate::developer_artifacts::register_home_workspace(
                    &environment,
                    &worker_state.workspaces,
                )
            },
            "Developer home workspace worker panicked",
        )
        .await
    }

    /// Scans the registered workspaces for generated developer artifacts.
    pub async fn scan_developer_artifacts(
        &self,
        workspace_ids: &[String],
        progress: Arc<dyn DeveloperArtifactScanSink>,
    ) -> Result<DeveloperArtifactScanResult, String> {
        self.platform_capabilities
            .capabilities()
            .require(
                PlatformFeature::DeveloperArtifacts,
                CapabilityAccess::Inspect,
            )
            .map_err(|error| error.to_string())?;

        // Resolve the workspace set and answer the Downloads consent prompt
        // before taking the storage read gate. macOS parks the probing thread
        // until the user answers, and every mutating storage command queues
        // behind that gate, so probing inside it would stall unrelated
        // operations on a dialog.
        let workspaces =
            crate::developer_artifacts::workspace_snapshot(workspace_ids, &self.state.workspaces)?;
        let downloads_access = if workspaces.iter().any(|workspace| workspace.whole_home) {
            let environment = self.environment.clone();
            crate::blocking::run_blocking(
                move || -> Result<_, String> {
                    Ok(crate::developer_artifacts::probe_downloads_access(
                        &environment,
                    ))
                },
                "Developer artifact downloads probe panicked",
            )
            .await?
        } else {
            // A scan that never looks at Downloads must not raise the prompt.
            FolderAccess::NotGated
        };

        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_for_worker = cancel.clone();
        let operation_gate = self.operation_gate.clone();
        let environment = self.environment.clone();
        let worker_state = self.state.clone();
        let rules = self.cleanup_rules()?;
        let permit = self.budgets.acquire_storage_read().await?;

        crate::blocking::run_blocking(
            move || {
                let _permit = permit;
                operation_gate.run_read(|| {
                    let mut emitted_result: Option<DeveloperArtifactScanResult> = None;
                    let mut active_scan_id: Option<String> = None;
                    let cancel_for_event = cancel.clone();
                    let inventory_result = DeveloperArtifactScanner::scan_workspaces_with_rules(
                        &environment,
                        &workspaces,
                        downloads_access,
                        cancel_for_worker,
                        |event| {
                            if let DeveloperArtifactScanEvent::Started { scan_id, .. } = &event {
                                active_scan_id = Some(scan_id.clone());
                                worker_state.register_developer_artifact_cancel(
                                    scan_id.clone(),
                                    cancel_for_event.clone(),
                                );
                            }
                            if let DeveloperArtifactScanEvent::Finished { result } = &event {
                                emitted_result = Some(result.clone());
                            }
                            progress.emit(event);
                        },
                        rules,
                    );
                    if let Some(scan_id) = active_scan_id.as_deref() {
                        worker_state.remove_developer_artifact_cancel(scan_id);
                    }
                    let inventory = inventory_result?;
                    let result =
                        emitted_result.unwrap_or_else(|| result_from_inventory(&inventory));
                    worker_state.project_scans.publish(inventory);
                    Ok::<_, String>(result)
                })
            },
            "Developer artifact scan worker panicked",
        )
        .await
    }

    /// The last inventory of exactly the saved project folders, while it is
    /// still fresh enough to plan from, as the result the scan returned.
    ///
    /// The Projects view can also scan a folder, or the whole home folder,
    /// that is not saved. Clean never acts on what such a scan found.
    pub fn current_developer_artifacts(&self) -> Option<DeveloperArtifactScanResult> {
        // Inclusion was decided with the rules in force at scan time. After
        // the person changes a rule, Clean must scan again rather than act on
        // the old decision (#504).
        let rules = self.cleanup_rules().ok()?;
        let saved = self.saved_project_folders().ok()?;
        self.state
            .project_scans
            .find(|inventory| {
                inventory.is_current_for(&rules)
                    && crate::developer_artifacts::covers_exactly(
                        &inventory.workspace_ids,
                        &saved,
                        &self.state.workspaces,
                    )
            })
            .as_ref()
            .map(crate::developer_artifacts::result_from_inventory)
    }

    /// Asks a running developer-artifact scan to stop.
    pub fn cancel_developer_artifact_scan(&self, scan_id: &str) -> Result<(), String> {
        let cancel = self
            .state
            .developer_artifact_cancel_signal(scan_id)
            .ok_or_else(|| "Developer artifact scan is no longer running".to_string())?;
        cancel.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Builds a one-shot removal plan from reviewed artifact IDs.
    pub async fn prepare_developer_artifact_removal(
        &self,
        scan_id: &str,
        selected_item_ids: &[String],
    ) -> Result<RemovalPlanPreview, String> {
        let plan = self
            .plan_artifact_removal(scan_id, selected_item_ids)
            .await?;
        self.store_reviewed_plan(plan)
    }

    /// The same for artifacts Clean chose by the person's rules. Nobody judged
    /// each of them, so the rules have to take it again when its turn comes.
    pub async fn prepare_chosen_artifact_removal(
        &self,
        scan_id: &str,
        chosen_item_ids: &[String],
    ) -> Result<RemovalPlanPreview, String> {
        let mut plan = self.plan_artifact_removal(scan_id, chosen_item_ids).await?;
        plan.chosen_by = Some(self.cleanup_rules()?);
        self.store_reviewed_plan(plan)
    }

    async fn plan_artifact_removal(
        &self,
        scan_id: &str,
        selected_item_ids: &[String],
    ) -> Result<RemovalPlan, String> {
        self.platform_capabilities
            .capabilities()
            .require(
                PlatformFeature::DeveloperArtifacts,
                CapabilityAccess::Mutate,
            )
            .map_err(|error| error.to_string())?;

        let inventory = self
            .state
            .project_scans
            .find(|inventory| inventory.scan_id == scan_id)
            .ok_or_else(|| {
                "neati looked at these project folders too long ago. Scan them again.".to_string()
            })?;

        let environment = self.environment.clone();
        let selected_item_ids = selected_item_ids.to_vec();
        let operation_gate = self.operation_gate.clone();
        let state = self.state.clone();
        let permit = self.budgets.acquire_storage_read().await?;
        crate::blocking::run_blocking(
            move || {
                let _permit = permit;
                operation_gate.run_read(|| {
                    let plan = RemovalPlanner::from_developer_artifacts(
                        &environment,
                        &inventory,
                        &selected_item_ids,
                    )?;
                    // No scan offers a folder again that is gone.
                    let gone: Vec<PathBuf> = plan
                        .left_out
                        .iter()
                        .filter(|item| item.already_gone)
                        .filter_map(|item| inventory.records.get(&item.item_id))
                        .map(|record| record.path.clone())
                        .collect();
                    state.project_scans.forget(&gone);
                    Ok(plan)
                })
            },
            "Developer artifact planning worker panicked",
        )
        .await
    }

    /// Lists the installed applications the uninstaller may review.
    pub async fn installed_apps(&self) -> Result<InstalledAppInventory, String> {
        self.platform_capabilities
            .capabilities()
            .require(PlatformFeature::InstalledApps, CapabilityAccess::Inspect)
            .map_err(|error| error.to_string())?;

        let operation_gate = self.operation_gate.clone();
        let environment = self.environment.clone();
        let permit = self.budgets.acquire_storage_read().await?;
        let inventory = crate::blocking::run_blocking(
            move || -> Result<_, String> {
                let _permit = permit;
                Ok(operation_gate.run_read(|| ApplicationScanner::scan(&environment)))
            },
            "Application inventory worker panicked",
        )
        .await?;

        let quality = inventory.quality;
        let skipped_entry_count = inventory.skipped_entry_count;
        let incomplete_reasons = inventory.incomplete_reasons.clone();
        let mut apps = inventory
            .records
            .values()
            .map(|record| record.app.clone())
            .collect::<Vec<_>>();
        apps.sort_by(|left, right| {
            left.name
                .to_ascii_lowercase()
                .cmp(&right.name.to_ascii_lowercase())
        });
        *self
            .state
            .app_inventory
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(inventory);

        Ok(InstalledAppInventory {
            apps,
            quality,
            skipped_entry_count,
            incomplete_reasons,
        })
    }

    /// Metadata-only review, kept separate from installed uninstall authority.
    pub async fn app_leftovers(&self) -> Result<AppLeftoverInventory, String> {
        self.platform_capabilities
            .capabilities()
            .require(PlatformFeature::InstalledApps, CapabilityAccess::Inspect)
            .map_err(|error| error.to_string())?;
        let operation_gate = self.operation_gate.clone();
        let environment = self.environment.clone();
        let permit = self.budgets.acquire_storage_read().await?;
        crate::blocking::run_blocking(
            move || -> Result<_, String> {
                let _permit = permit;
                Ok(operation_gate.run_read(|| crate::applications::leftovers::scan(&environment)))
            },
            "Application resource review worker panicked",
        )
        .await
    }

    /// The icon of one listed application as a data URL, or `None` when it
    /// ships none neati can read.
    pub async fn app_icon(&self, app_id: &str) -> Result<Option<String>, String> {
        let record = self.listed_app(app_id)?;
        crate::blocking::run_blocking(
            move || -> Result<_, String> {
                use base64::Engine as _;
                Ok(ApplicationScanner::icon(&record).map(|png| {
                    format!(
                        "data:image/png;base64,{}",
                        base64::engine::general_purpose::STANDARD.encode(png)
                    )
                }))
            },
            "Application icon worker panicked",
        )
        .await
    }

    /// One application of the inventory the window is showing.
    pub(super) fn listed_app(
        &self,
        app_id: &str,
    ) -> Result<crate::applications::AppRecord, String> {
        self.state
            .app_inventory
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .and_then(|inventory| inventory.records.get(app_id).cloned())
            .ok_or_else(|| "The list of apps changed. Refresh and try again.".to_string())
    }

    /// Inspects one installed application and the data related to it.
    pub async fn inspect_app_uninstall(
        &self,
        app_id: &str,
    ) -> Result<AppUninstallInspection, String> {
        self.platform_capabilities
            .capabilities()
            .require(PlatformFeature::AppUninstall, CapabilityAccess::Inspect)
            .map_err(|error| error.to_string())?;

        let operation_gate = self.operation_gate.clone();
        let environment = self.environment.clone();
        let app_id = app_id.to_string();
        let permit = self.budgets.acquire_storage_read().await?;
        let inventory = self
            .state
            .app_inventory
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
            .filter(|inventory| {
                neati_core::domain::is_within_window(
                    inventory.created_at,
                    unix_timestamp(),
                    INVENTORY_TTL_SECS,
                )
            })
            .ok_or_else(|| "Application inventory expired. Refresh applications.".to_string())?;

        let inspection = crate::blocking::run_blocking(
            move || {
                let _permit = permit;
                operation_gate
                    .run_read(|| ApplicationScanner::inspect(&environment, &inventory, &app_id))
            },
            "App inspection worker panicked",
        )
        .await?;

        let result = inspection.inspection.clone();
        *self
            .state
            .app_inspection
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(inspection);
        Ok(result)
    }

    /// Builds a one-shot removal plan from a reviewed app inspection.
    pub fn prepare_app_uninstall(
        &self,
        inspection_id: &str,
        selected_related_ids: &[String],
    ) -> Result<RemovalPlanPreview, String> {
        self.platform_capabilities
            .capabilities()
            .require(PlatformFeature::AppUninstall, CapabilityAccess::Mutate)
            .map_err(|error| error.to_string())?;

        let inspection = self
            .state
            .app_inspection
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
            .filter(|inspection| inspection.inspection.inspection_id == inspection_id)
            .filter(|inspection| {
                neati_core::domain::is_within_window(
                    inspection.created_at,
                    unix_timestamp(),
                    INVENTORY_TTL_SECS,
                )
            })
            .ok_or_else(|| "App uninstall review expired. Review the app again.".to_string())?;

        self.store_reviewed_plan(RemovalPlanner::from_app_inspection(
            &self.environment,
            &inspection,
            selected_related_ids,
        )?)
    }

    /// Executes a reviewed Trash plan exactly once.
    ///
    /// The plan is consumed inside the storage write gate, so two windows
    /// cannot remove the same reviewed items and the plan cannot be replayed.
    pub async fn execute_removal_plan(&self, plan_id: uuid::Uuid) -> Result<RemovalResult, String> {
        let operation_gate = self.operation_gate.clone();
        let environment = self.environment.clone();
        let executor = self.removal_executor.clone();
        let state = self.state.clone();
        let settings = self.settings.clone();

        crate::blocking::run_blocking(
            move || {
                execute_removal_plan_in_gate(
                    &state,
                    &operation_gate,
                    &environment,
                    &executor,
                    plan_id,
                    unix_timestamp,
                    || rules_in_force(settings.as_deref()),
                )
            },
            "Trash execution worker panicked",
        )
        .await
    }

    /// Stores a freshly built plan and returns its preview with the store's TTL.
    ///
    /// The expiry the user sees comes from the same lifecycle that enforces it,
    /// so the displayed window cannot drift from the one that refuses a stale
    /// plan.
    fn store_reviewed_plan(&self, plan: RemovalPlan) -> Result<RemovalPlanPreview, String> {
        let preview = plan.preview(self.state.removal_plans.ttl_seconds());
        self.state.store_plan(plan)?;
        Ok(preview)
    }
}

fn execute_removal_plan_in_gate(
    state: &StorageWorkflowState,
    operation_gate: &StorageOperationGate,
    environment: &PlatformEnvironment,
    executor: &RemovalExecutor,
    plan_id: uuid::Uuid,
    now: impl FnOnce() -> u64,
    rules: impl FnOnce() -> Result<crate::models::CleanupRules, String>,
) -> Result<RemovalResult, String> {
    operation_gate.run_write(|| {
        let mut plan = state
            .removal_plans
            .take_valid(plan_id, now())
            .map_err(|error| error.to_string())?;
        if plan.chosen_by.is_some() {
            // A rule the person turned off since then chooses nothing anymore.
            plan.chosen_by = Some(rules()?);
        }
        let folders = plan.project_folders();
        let result = executor.execute(environment, plan);
        let removed: Vec<PathBuf> = result
            .items
            .iter()
            .filter(|item| item.status.took_something() || item.already_gone)
            .filter_map(|item| folders.get(&item.item_id).cloned())
            .collect();
        state.project_scans.forget(&removed);
        Ok(result)
    })
}

fn rules_in_force(
    settings: Option<&super::SettingsAuthority>,
) -> Result<crate::models::CleanupRules, String> {
    match settings {
        Some(settings) => Ok(settings.snapshot()?.cleanup_rules),
        None => Ok(crate::models::CleanupRules::default()),
    }
}

impl StorageWorkflowState {
    fn register_large_file_cancel(&self, scan_id: String, signal: Arc<AtomicBool>) {
        self.large_file_cancel.register(scan_id, signal);
    }

    fn register_developer_artifact_cancel(&self, scan_id: String, signal: Arc<AtomicBool>) {
        self.developer_artifact_cancel.register(scan_id, signal);
    }

    fn remove_large_file_cancel(&self, scan_id: &str) {
        self.large_file_cancel.remove(scan_id);
    }

    fn remove_developer_artifact_cancel(&self, scan_id: &str) {
        self.developer_artifact_cancel.remove(scan_id);
    }

    fn large_file_cancel_signal(&self, scan_id: &str) -> Option<Arc<AtomicBool>> {
        self.large_file_cancel.signal(scan_id)
    }

    fn developer_artifact_cancel_signal(&self, scan_id: &str) -> Option<Arc<AtomicBool>> {
        self.developer_artifact_cancel.signal(scan_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use neati_platform::path_algebra::PathFlavor;
    use std::sync::atomic::AtomicU64;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    /// The storage workflow's side of cancellation: the handle a scan
    /// registers is the one its cancel reaches, and removing it ends that.
    /// The registry's own bounds (TTL, cap, recovery) are tested where the type
    /// lives, in `services::cancellation`.
    #[test]
    fn a_registered_scan_cancel_reaches_the_signal_it_registered() {
        let state = StorageWorkflowState::default();
        let signal = Arc::new(AtomicBool::new(false));
        state.register_large_file_cancel("scan-1".to_string(), signal.clone());

        let reached = state
            .large_file_cancel_signal("scan-1")
            .expect("the registered handle is reachable");
        reached.store(true, Ordering::Relaxed);
        assert!(signal.load(Ordering::Relaxed));

        state.remove_large_file_cancel("scan-1");
        assert!(
            state.large_file_cancel_signal("scan-1").is_none(),
            "a finished scan's handle is removed, not left to expire"
        );
    }

    #[test]
    fn trash_plan_ttl_is_checked_after_waiting_for_the_write_gate() {
        let state = Arc::new(StorageWorkflowState::default());
        let plan_id = uuid::Uuid::new_v4();
        state
            .removal_plans
            .insert(
                RemovalPlan {
                    id: plan_id,
                    created_at: 1_000,
                    inventory_id: "inventory".to_string(),
                    targets: Vec::new(),
                    chosen_by: None,
                    left_out: Vec::new(),
                },
                1_000,
            )
            .unwrap();

        let operation_gate = StorageOperationGate::default();
        let blocking_gate = operation_gate.clone();
        let (read_entered_tx, read_entered_rx) = mpsc::channel();
        let (release_read_tx, release_read_rx) = mpsc::channel();
        let reader = thread::spawn(move || {
            blocking_gate.run_read(|| {
                read_entered_tx.send(()).unwrap();
                release_read_rx.recv().unwrap();
            });
        });
        read_entered_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("read operation did not acquire the gate");

        let now = Arc::new(AtomicU64::new(1_299));
        let worker_state = state.clone();
        let worker_gate = operation_gate.clone();
        let worker_now = now.clone();
        let backend = Arc::new(neati_platform::MockRemovalBackend::new());
        let worker_backend = backend.clone();
        let (write_attempted_tx, write_attempted_rx) = mpsc::channel();
        let worker = thread::spawn(move || {
            let environment = PlatformEnvironment::simulated(PathFlavor::current());
            let executor = RemovalExecutor::new(worker_backend);
            write_attempted_tx.send(()).unwrap();
            execute_removal_plan_in_gate(
                &worker_state,
                &worker_gate,
                &environment,
                &executor,
                plan_id,
                || worker_now.load(Ordering::SeqCst),
                || Ok(Default::default()),
            )
        });

        // The request began while the plan was fresh. It expires while the
        // worker waits for the read operation to release the write gate.
        write_attempted_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("Trash execution did not attempt to enter the write gate");
        now.store(1_300, Ordering::SeqCst);
        release_read_tx.send(()).unwrap();

        let error = worker
            .join()
            .unwrap()
            .expect_err("a plan stale at mutation time must be refused");
        assert!(error.contains("expired"), "unexpected error: {error}");
        assert!(
            backend.removed().is_empty(),
            "the Trash port was not reached"
        );
        reader.join().unwrap();
    }
    /// Two saved project folders, each with a build folder nobody has open.
    struct Projects {
        root: tempfile::TempDir,
        service: StorageService,
        settings: Arc<super::super::SettingsAuthority>,
        removed: Arc<neati_platform::MockRemovalBackend>,
    }

    struct Quiet;
    impl DeveloperArtifactScanSink for Quiet {
        fn emit(&self, _event: DeveloperArtifactScanEvent) {}
    }

    struct Everything;
    impl PlatformCapabilitiesProvider for Everything {
        fn capabilities(&self) -> crate::models::PlatformCapabilities {
            crate::models::PlatformCapabilities::macos()
        }
    }

    impl Projects {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let home = std::fs::canonicalize(root.path()).unwrap();
            let folders: Vec<String> = ["work", "play"]
                .iter()
                .map(|name| {
                    let project = home.join(name).join("app");
                    std::fs::create_dir_all(project.join("target/assets")).unwrap();
                    std::fs::write(project.join("Cargo.toml"), "[package]\nname='app'\n").unwrap();
                    std::fs::write(project.join("target/assets/out.bin"), b"built").unwrap();
                    std::fs::write(project.join("target/CACHEDIR.TAG"), b"Signature").unwrap();
                    home.join(name).display().to_string()
                })
                .collect();
            let environment = PlatformEnvironment::simulated(PathFlavor::current())
                .with_home(&home)
                .with_temp_dir(home.join("tmp"))
                .with_tool("git", PathBuf::from("/usr/bin/git"));
            let settings = Arc::new(super::super::SettingsAuthority::new(
                crate::models::NeatiSettings {
                    project_folders: folders,
                    ..Default::default()
                },
            ));
            let removed = Arc::new(neati_platform::MockRemovalBackend::new());
            let executor = RemovalExecutor::new(removed.clone()).with_open_file_probe(Arc::new(
                neati_platform::open_files::FixedOpenFileProbe(
                    neati_platform::open_files::OpenFileState::Idle,
                ),
            ));
            let service = StorageService::new(
                StorageOperationGate::default(),
                Arc::new(ExecutionBudgets::new()),
                Arc::new(environment),
                Arc::new(executor),
                Arc::new(neati_platform::NativeSystemActions),
                Arc::new(Everything),
            )
            .with_settings(settings.clone());
            Self {
                root,
                service,
                settings,
                removed,
            }
        }

        async fn scan(&self, folders: &[String]) -> DeveloperArtifactScanResult {
            self.service
                .scan_developer_artifacts(folders, Arc::new(Quiet))
                .await
                .unwrap()
        }
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_look_at_one_folder_keeps_the_list_another_window_shows() {
        let projects = Projects::new();
        let service = &projects.service;
        let restored = service.restore_developer_workspaces().await.unwrap();
        let ids: Vec<String> = restored
            .workspaces
            .iter()
            .map(|folder| folder.id.clone())
            .collect();
        assert_eq!(ids.len(), 2);
        let home = projects.scan(&ids).await;
        assert_eq!(home.items.len(), 2);

        // The Projects page looks at one of them on its own.
        let page = projects.scan(&ids[..1]).await;
        assert_ne!(page.scan_id, home.scan_id);
        let current = service.current_developer_artifacts().unwrap();
        assert_eq!(current.scan_id, home.scan_id, "both saved folders");

        let chosen: Vec<String> = home.items.iter().map(|item| item.id.clone()).collect();
        let plan = service
            .prepare_chosen_artifact_removal(&home.scan_id, &chosen)
            .await
            .unwrap();
        let result = service.execute_removal_plan(plan.id).await.unwrap();
        assert_eq!(result.removed_count, 2, "{result:?}");

        // What is gone is offered by neither list any more.
        assert!(service
            .current_developer_artifacts()
            .unwrap()
            .items
            .is_empty());
        assert!(service
            .prepare_developer_artifact_removal(&page.scan_id, &[page.items[0].id.clone()])
            .await
            .is_err());
        drop(projects.root);
    }

    /// What happened to each folder is told, also when none of them goes.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_run_that_removes_nothing_says_why_for_each_folder() {
        let projects = Projects::new();
        let service = &projects.service;
        let home = std::fs::canonicalize(projects.root.path()).unwrap();
        let restored = service.restore_developer_workspaces().await.unwrap();
        let folders: Vec<String> = restored.workspaces.iter().map(|it| it.id.clone()).collect();
        let found = projects.scan(&folders).await;
        assert_eq!(found.items.len(), 2);
        let ids: Vec<String> = found.items.iter().map(|item| item.id.clone()).collect();
        let id_in = |folder: &str| {
            let inside = home.join(folder).display().to_string();
            let item = found.items.iter().find(|it| it.path.starts_with(&inside));
            item.unwrap().id.clone()
        };

        std::fs::write(home.join("work/app/target/plan.md"), "only here").unwrap();
        std::fs::remove_dir_all(home.join("play/app/target")).unwrap();
        let plan = service
            .prepare_chosen_artifact_removal(&found.scan_id, &ids)
            .await
            .unwrap();
        assert_eq!(plan.item_count, 0);
        let result = service.execute_removal_plan(plan.id).await.unwrap();
        assert_eq!((result.removed_count, result.skipped_count), (0, 1));
        assert_eq!(result.removed_allocated_size, 0);
        let said = |folder: &str| {
            let id = id_in(folder);
            result.items.iter().find(|item| item.item_id == id).unwrap()
        };
        let stays = said("work");
        assert_eq!(stays.status, crate::models::CleanStatus::Skipped);
        assert!(stays.message.contains("no build wrote"), "{stays:?}");
        assert!(!stays.already_gone);
        assert!(said("play").already_gone);
        assert!(projects.removed.removed().is_empty());

        // The next preview does not offer the one that is gone.
        let current = service.current_developer_artifacts().unwrap();
        assert_eq!(current.items.len(), 1);
        assert_eq!(current.items[0].id, id_in("work"));
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn what_rules_chose_goes_only_while_the_rules_of_that_moment_take_it() {
        let projects = Projects::new();
        let service = &projects.service;
        let restored = service.restore_developer_workspaces().await.unwrap();
        let scan = projects.scan(&[restored.workspaces[0].id.clone()]).await;
        let one = [scan.items[0].id.clone()];
        let chosen = service
            .prepare_chosen_artifact_removal(&scan.scan_id, &one)
            .await
            .unwrap();
        let picked = service
            .prepare_developer_artifact_removal(&scan.scan_id, &one)
            .await
            .unwrap();

        // While the question is open, the person turns the rule up.
        let mut settings = projects.settings.snapshot().unwrap();
        settings.cleanup_rules.build_output_min_idle_days = 30;
        projects.settings.replace(settings).unwrap();
        let result = service.execute_removal_plan(chosen.id).await.unwrap();
        assert_eq!(result.removed_count, 0);
        assert!(
            result.items[0].message.contains("worked on"),
            "{}",
            result.items[0].message
        );
        assert!(projects.removed.removed().is_empty());

        // Their own pick does not depend on a rule.
        let result = service.execute_removal_plan(picked.id).await.unwrap();
        assert_eq!(result.removed_count, 1, "{result:?}");
    }
}
