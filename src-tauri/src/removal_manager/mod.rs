use crate::applications::AppInspectionRecord;
use crate::developer_artifacts::artifact_relative_is_allowed;
use crate::developer_artifacts::DeveloperArtifactInventory;
use crate::large_files::{
    allowed_large_file_root, identity_from_path, is_allowed_large_file_path, LargeFileInventory,
};
use crate::models::{
    DeveloperArtifactKind, DeveloperArtifactStatus, RemovalItemResult, RemovalPlanPreview,
    RemovalResult, ReviewedFileIdentity,
};
use crate::safety::{Blacklist, SymlinkGuard};
use neati_platform::description::PlatformEnvironment;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use sysinfo::{ProcessesToUpdate, System};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct RemovalTarget {
    pub item_id: String,
    pub path: PathBuf,
    pub identity: ReviewedFileIdentity,
    pub logical_size: u64,
    pub allocated_size: u64,
    pub size_is_lower_bound: bool,
    pub scope: RemovalScope,
}

#[derive(Debug, Clone)]
pub enum RemovalScope {
    LargeFile {
        approved_parent: PathBuf,
    },
    AppBundle,
    AppRelated,
    DeveloperArtifact {
        workspace_root: PathBuf,
        workspace_identity: ReviewedFileIdentity,
        project_root: PathBuf,
        project_identity: Box<ReviewedFileIdentity>,
        artifact_relative: PathBuf,
        marker_identities: Vec<(PathBuf, ReviewedFileIdentity)>,
        kind: DeveloperArtifactKind,
        framework_fingerprint: Option<String>,
        framework_snapshot: Option<Box<neati_platform::temporary_storage::TemporaryUnitSnapshot>>,
        /// The frozen superseded units of a `CargoStaleUnits` target (#537).
        /// The target itself is never removed; only these units, each still
        /// unused since its cutoff.
        stale_units: Vec<crate::developer_artifacts::cargo_units::StaleUnit>,
    },
}

#[derive(Debug, Clone)]
pub struct RemovalPlan {
    pub id: Uuid,
    pub created_at: u64,
    pub inventory_id: String,
    pub targets: Vec<RemovalTarget>,
}

impl crate::services::OneShotPlan for RemovalPlan {
    fn plan_id(&self) -> Uuid {
        self.id
    }

    fn created_at(&self) -> u64 {
        self.created_at
    }
}

impl RemovalPlan {
    /// The preview shown for review, with the window the store enforces.
    ///
    /// The TTL is a parameter for the same reason it is on `DeletePlan`: the
    /// bounded store owns the lifecycle, so the number the interface displays
    /// cannot drift from the number that refuses a stale plan.
    pub fn preview(&self, ttl_secs: u64) -> RemovalPlanPreview {
        RemovalPlanPreview {
            id: self.id,
            item_count: self.targets.len(),
            logical_size: self.targets.iter().map(|target| target.logical_size).sum(),
            allocated_size: self
                .targets
                .iter()
                .map(|target| target.allocated_size)
                .sum(),
            expires_at: self.created_at.saturating_add(ttl_secs),
            size_is_lower_bound: self.targets.iter().any(|target| target.size_is_lower_bound),
        }
    }
}

pub struct RemovalPlanner;

impl RemovalPlanner {
    pub fn from_large_files(
        inventory: &LargeFileInventory,
        selected_ids: &[String],
    ) -> Result<RemovalPlan, String> {
        if selected_ids.is_empty() {
            return Err("Select at least one file to permanently delete.".to_string());
        }
        let mut targets = Vec::with_capacity(selected_ids.len());
        let mut seen = HashSet::with_capacity(selected_ids.len());
        for id in selected_ids {
            if !seen.insert(id) {
                continue;
            }
            let record = inventory
                .records
                .get(id)
                .ok_or_else(|| "The large-file inventory changed. Scan again.".to_string())?;
            let parent = record
                .path
                .parent()
                .ok_or_else(|| "Invalid file parent".to_string())?
                .to_path_buf();
            targets.push(RemovalTarget {
                item_id: id.clone(),
                path: record.path.clone(),
                identity: record.identity.clone(),
                logical_size: record.item.logical_size,
                allocated_size: record.item.allocated_size,
                size_is_lower_bound: false,
                scope: RemovalScope::LargeFile {
                    approved_parent: parent,
                },
            });
        }
        Ok(RemovalPlan {
            id: Uuid::new_v4(),
            created_at: unix_timestamp(),
            inventory_id: inventory.scan_id.clone(),
            targets,
        })
    }

    pub fn from_app_inspection(
        environment: &PlatformEnvironment,
        inspection: &AppInspectionRecord,
        selected_related_ids: &[String],
    ) -> Result<RemovalPlan, String> {
        if environment.flavor().is_windows() {
            return Err("Application uninstallation is not supported on Windows.".to_string());
        }
        let mut targets = Vec::new();
        let app_size = &inspection.inspection.app;
        targets.push(RemovalTarget {
            item_id: inspection.inspection.app.id.clone(),
            path: inspection.app_path.clone(),
            identity: inspection.app_identity.clone(),
            logical_size: app_size.logical_size,
            allocated_size: app_size.allocated_size,
            size_is_lower_bound: app_size.size_quality != crate::models::ObservationQuality::Fresh,
            scope: RemovalScope::AppBundle,
        });

        let mut seen = HashSet::with_capacity(selected_related_ids.len());
        for id in selected_related_ids {
            if !seen.insert(id) {
                continue;
            }
            let record = inspection.related.get(id).ok_or_else(|| {
                "The app inspection changed. Review the uninstall again.".to_string()
            })?;
            targets.push(RemovalTarget {
                item_id: id.clone(),
                path: record.path.clone(),
                identity: record.identity.clone(),
                logical_size: record.item.logical_size,
                allocated_size: record.item.allocated_size,
                size_is_lower_bound: record.item.quality
                    != crate::models::ObservationQuality::Fresh,
                scope: RemovalScope::AppRelated,
            });
        }

        Ok(RemovalPlan {
            id: Uuid::new_v4(),
            created_at: unix_timestamp(),
            inventory_id: inspection.inspection.inspection_id.clone(),
            targets,
        })
    }

    pub fn from_developer_artifacts(
        environment: &PlatformEnvironment,
        inventory: &DeveloperArtifactInventory,
        selected_ids: &[String],
    ) -> Result<RemovalPlan, String> {
        if selected_ids.is_empty() {
            return Err(
                "Select at least one developer artifact to permanently delete.".to_string(),
            );
        }
        if inventory.cancelled {
            return Err(
                "This scan was cancelled. Scan the workspace again before cleanup.".to_string(),
            );
        }
        let mut targets = Vec::with_capacity(selected_ids.len());
        let mut seen = HashSet::with_capacity(selected_ids.len());
        for id in selected_ids {
            if !seen.insert(id) {
                continue;
            }
            let record = inventory.records.get(id).ok_or_else(|| {
                "The developer-artifact inventory changed. Scan the workspace again.".to_string()
            })?;
            match record.artifact.status {
                DeveloperArtifactStatus::Complete => {}
                DeveloperArtifactStatus::MeasurementIncomplete => {}
                DeveloperArtifactStatus::SafetyBlocked => {
                    return Err(format!(
                        "{} is blocked because its cleanup safety checks could not be verified.",
                        record.artifact.project_name
                    ));
                }
                DeveloperArtifactStatus::ScanCancelled => {
                    return Err(format!(
                        "{} was not fully scanned. Scan the workspace again before cleanup.",
                        record.artifact.project_name
                    ));
                }
                DeveloperArtifactStatus::ObservationOnly => {
                    return Err(
                        "Framework output is observation-only; cleanup is unavailable.".into(),
                    );
                }
            }
            if !record.artifact.ownership.allows_cleanup() {
                return Err(record
                    .artifact
                    .ownership
                    .refusal_message()
                    .unwrap_or("Artifact ownership is unverified.")
                    .into());
            }
            if record.artifact.kind == crate::models::DeveloperArtifactKind::CargoStaleUnits {
                if record.stale_units.is_empty() {
                    return Err("No superseded build units remain. Scan again.".into());
                }
                // Removing the whole build folder already removes these units.
                let whole_selected = selected_ids.iter().any(|other| {
                    other != id
                        && inventory.records.get(other).is_some_and(|whole| {
                            whole.artifact.kind == crate::models::DeveloperArtifactKind::CargoTarget
                                && whole.path == record.path
                        })
                });
                if whole_selected {
                    continue;
                }
            }
            let target = RemovalTarget {
                item_id: id.clone(),
                path: record.path.clone(),
                identity: record.identity.clone(),
                logical_size: record.artifact.logical_bytes,
                allocated_size: record.artifact.allocated_bytes,
                size_is_lower_bound: record.artifact.status
                    == DeveloperArtifactStatus::MeasurementIncomplete,
                scope: RemovalScope::DeveloperArtifact {
                    workspace_root: record.workspace_path.clone(),
                    workspace_identity: record.workspace_identity.clone(),
                    project_root: record.project_root.clone(),
                    project_identity: Box::new(record.project_identity.clone()),
                    artifact_relative: record.artifact_relative.clone(),
                    marker_identities: record.marker_identities.clone(),
                    kind: record.artifact.kind,
                    framework_fingerprint:
                        crate::developer_artifacts::verify_framework_generated_contract(
                            environment,
                            &record.project_root,
                            &record.path,
                            record.artifact.kind,
                            &AtomicBool::new(false),
                        )?,
                    framework_snapshot: crate::developer_artifacts::framework_generated_kind(
                        record.artifact.kind,
                    )
                    .map(|format| {
                        neati_platform::temporary_storage::snapshot_framework_unit(
                            environment,
                            &record.project_root,
                            &record.path,
                            format,
                            &AtomicBool::new(false),
                        )
                    })
                    .transpose()?
                    .map(Box::new),
                    stale_units: record.stale_units.clone(),
                },
            };
            // Preparation re-derives ownership and scope rather than trusting
            // a discovery verdict or a complete byte measurement.
            validate_target(environment, &target)?;
            if targets.iter().any(|prior: &RemovalTarget| {
                prior.path.starts_with(&target.path) || target.path.starts_with(&prior.path)
            }) {
                return Err("A whole artifact and its child overlap. Select one removal scope per directory.".into());
            }
            targets.push(target);
        }
        if targets.is_empty() {
            return Err(
                "Select at least one developer artifact to permanently delete.".to_string(),
            );
        }
        Ok(RemovalPlan {
            id: Uuid::new_v4(),
            created_at: unix_timestamp(),
            inventory_id: inventory.scan_id.clone(),
            targets,
        })
    }
}

/// A reviewed target that passed execution-time validation.
///
/// The type has no constructor outside this module: [`validate_target`]
/// produces it immediately before removal, and it is what [`RemovalExecutor`]
/// passes to the port. Its purpose is to keep the ordering of
/// validate-then-remove structural inside the reviewed-storage context, not to
/// seal the port itself: the port is a raw OS primitive, and the authority is
/// this layer's validation plus the fact that `RemovalExecutor` holds the only
/// production handle to the backend.
#[derive(Debug)]
struct ApprovedRemovalTarget<'a> {
    target: &'a RemovalTarget,
}

impl<'a> ApprovedRemovalTarget<'a> {
    fn new(target: &'a RemovalTarget) -> Self {
        Self { target }
    }

    /// The reviewed path to remove.
    fn path(&self) -> &Path {
        &self.target.path
    }
}

/// Permanently removes reviewed targets, one at a time.
///
/// The executor owns the backend, so the raw port is not reachable from a
/// command, a service, or any other module that could hand it a path: the only
/// production call site is [`Self::execute`], which validates each target
/// immediately before removal.
pub struct RemovalExecutor {
    backend: Arc<dyn neati_platform::RemovalBackend>,
    /// Replaces the native final use probe in tests only (#489).
    final_use_probe: Option<Arc<neati_platform::temporary_storage::FinalUseProbe>>,
    /// The open-file check repeated immediately before a project build output
    /// is removed (#494). Native in production.
    open_files: Arc<dyn neati_platform::open_files::OpenFileProbe>,
}

impl RemovalExecutor {
    /// Builds the executor with the backend this process removes through.
    ///
    /// The composition root decides which adapter is in use — the native one in
    /// production, a recording one in a test — and every reviewed-storage
    /// workflow goes through that decision.
    pub fn new(backend: Arc<dyn neati_platform::RemovalBackend>) -> Self {
        Self {
            backend,
            final_use_probe: None,
            open_files: Arc::new(neati_platform::open_files::NativeOpenFileProbe),
        }
    }

    /// Supplies the open-file check used before a build output is removed,
    /// so a test states the use it wants instead of depending on lsof timing.
    pub fn with_open_file_probe(
        mut self,
        probe: Arc<dyn neati_platform::open_files::OpenFileProbe>,
    ) -> Self {
        self.open_files = probe;
        self
    }

    /// Supplies the final use probe, so a test's verdict does not depend on
    /// how fast `lsof` answers on a loaded runner (#489). Production always
    /// uses the native probe; this does not exist outside tests.
    #[cfg(test)]
    pub(crate) fn with_final_use_probe(
        mut self,
        probe: Arc<neati_platform::temporary_storage::FinalUseProbe>,
    ) -> Self {
        self.final_use_probe = Some(probe);
        self
    }

    /// Removes every target of `plan`, validating each immediately before removal.
    pub fn execute(
        &self,
        environment: &PlatformEnvironment,
        mut plan: RemovalPlan,
    ) -> RemovalResult {
        // Trims remove units inside a kept build folder (#537); everything
        // else is a whole reviewed target.
        let (trims, whole): (Vec<RemovalTarget>, Vec<RemovalTarget>) =
            plan.targets.drain(..).partition(|target| {
                matches!(
                    &target.scope,
                    RemovalScope::DeveloperArtifact { stale_units, .. } if !stale_units.is_empty()
                )
            });
        plan.targets = whole;
        let mut result = self.execute_whole(environment, plan);
        for target in &trims {
            self.execute_trim(environment, target, &mut result);
        }
        result
    }

    /// Removes the frozen superseded units of one build folder (#537). The
    /// folder's scope, ownership and an exact open-file check of the whole
    /// folder are re-derived first; each unit is then re-checked immediately
    /// before the identity-bound backend removes it, and a unit a build used
    /// since review stays.
    fn execute_trim(
        &self,
        environment: &PlatformEnvironment,
        target: &RemovalTarget,
        result: &mut RemovalResult,
    ) {
        let RemovalScope::DeveloperArtifact { stale_units, .. } = &target.scope else {
            return;
        };
        let refused = validate_target_with_probe(environment, target, &probe_ownership)
            .err()
            .or_else(|| build_output_use_refusal(target, self.open_files.as_ref()).err());
        if let Some(message) = refused {
            result.skipped_count += 1;
            result.items.push(RemovalItemResult {
                item_id: target.item_id.clone(),
                success: false,
                message,
            });
            return;
        }
        let mut removed = 0usize;
        let mut removed_bytes = 0u64;
        let mut kept: std::collections::BTreeMap<String, usize> = Default::default();
        for unit in stale_units {
            let check =
                || match crate::developer_artifacts::cargo_units::refusal_now(&target.path, unit) {
                    Some(reason) => Err(reason.to_string()),
                    None => Ok(()),
                };
            let outcome = check().and_then(|()| {
                self.backend.remove_checked(
                    &target.path.join(&unit.relative),
                    unit.identity.entity(),
                    &|_| check(),
                )
            });
            match outcome {
                Ok(()) => {
                    removed += 1;
                    removed_bytes = removed_bytes.saturating_add(unit.allocated_bytes);
                }
                Err(reason) => *kept.entry(reason).or_default() += 1,
            }
        }
        let kept_count: usize = kept.values().sum();
        let reasons = kept
            .iter()
            .map(|(reason, count)| format!("{count} kept: {reason}"))
            .collect::<Vec<_>>()
            .join(" ");
        if removed == 0 {
            result.failed_count += 1;
            result.items.push(RemovalItemResult {
                item_id: target.item_id.clone(),
                success: false,
                message: format!("No superseded build unit was removed. {reasons}"),
            });
            return;
        }
        if target.size_is_lower_bound || kept_count > 0 {
            result.size_is_lower_bound |= target.size_is_lower_bound;
        }
        result.removed_count += 1;
        result.removed_allocated_size = result.removed_allocated_size.saturating_add(removed_bytes);
        result.items.push(RemovalItemResult {
            item_id: target.item_id.clone(),
            success: true,
            message: if kept_count == 0 {
                format!("Permanently removed {removed} superseded build units")
            } else {
                format!("Permanently removed {removed} superseded build units. {reasons}")
            },
        });
    }

    fn execute_whole(&self, environment: &PlatformEnvironment, plan: RemovalPlan) -> RemovalResult {
        let backend = self.backend.as_ref();
        let final_use_probe: &dyn Fn(
            &PlatformEnvironment,
            &std::path::Path,
            &[i32],
        ) -> neati_core::application::dto::temporary_storage::TemporaryUsageObservation =
            match &self.final_use_probe {
                Some(probe) => probe.as_ref(),
                None => &neati_platform::temporary_storage::native_final_use_probe,
            };
        Self::execute_with(environment, plan, |approved| {
            if let RemovalScope::DeveloperArtifact {
                project_root,
                kind,
                framework_fingerprint: Some(expected),
                framework_snapshot: Some(snapshot),
                ..
            } = &approved.target.scope
            {
                return neati_platform::temporary_storage::remove_reviewed_framework_unit_with_probe(
                    environment,
                    snapshot,
                    backend,
                    final_use_probe,
                    &|staged| {
                        let ownership =
                            neati_platform::artifact_ownership::probe_staged_artifact_ownership(
                                environment,
                                project_root,
                                approved.path(),
                                staged,
                                &AtomicBool::new(false),
                            );
                        if let Some(reason) = ownership.refusal_message() {
                            return Err(reason.into());
                        }
                        crate::developer_artifacts::recheck_staged_framework_contract(
                            environment,
                            project_root,
                            staged,
                            *kind,
                            expected,
                        )
                    },
                    &|| {
                        crate::developer_artifacts::recheck_framework_metadata(
                            project_root,
                            *kind,
                            expected,
                        )
                    },
                );
            }
            let open_files = self.open_files.as_ref();
            backend.remove_checked(approved.path(), approved.target.identity.entity(), &|_| {
                validate_target_with_probe(environment, approved.target, &probe_ownership)?;
                build_output_use_refusal(approved.target, open_files)
            })
        })
    }

    fn execute_with<F>(
        environment: &PlatformEnvironment,
        plan: RemovalPlan,
        remove_permanently: F,
    ) -> RemovalResult
    where
        F: FnMut(&ApprovedRemovalTarget<'_>) -> Result<(), String>,
    {
        Self::execute_with_probe(environment, plan, remove_permanently, &probe_ownership)
    }

    fn execute_with_probe<F>(
        environment: &PlatformEnvironment,
        plan: RemovalPlan,
        mut remove_permanently: F,
        ownership_probe: &OwnershipProbe<'_>,
    ) -> RemovalResult
    where
        F: FnMut(&ApprovedRemovalTarget<'_>) -> Result<(), String>,
    {
        let mut result = RemovalResult {
            removed_count: 0,
            failed_count: 0,
            skipped_count: 0,
            removed_allocated_size: 0,
            items: Vec::new(),
            size_is_lower_bound: false,
        };

        let app_uninstall = matches!(
            plan.targets.first().map(|target| &target.scope),
            Some(RemovalScope::AppBundle)
        );
        let mut app_bundle_removed = !app_uninstall;

        for (index, target) in plan.targets.into_iter().enumerate() {
            if app_uninstall && index > 0 && !app_bundle_removed {
                result.skipped_count += 1;
                result.items.push(RemovalItemResult {
                    item_id: target.item_id,
                    success: false,
                    message: "Skipped because the reviewed app bundle was not permanently removed."
                        .to_string(),
                });
                continue;
            }
            match validate_target_with_probe(environment, &target, ownership_probe) {
                Ok(approved) => match remove_permanently(&approved) {
                    Ok(()) => {
                        if matches!(target.scope, RemovalScope::AppBundle) {
                            app_bundle_removed = true;
                        }
                        if target.size_is_lower_bound {
                            result.size_is_lower_bound = true;
                        }
                        result.removed_count += 1;
                        result.removed_allocated_size = result
                            .removed_allocated_size
                            .saturating_add(target.allocated_size);
                        result.items.push(RemovalItemResult {
                            item_id: target.item_id,
                            success: true,
                            message: "Permanently removed".to_string(),
                        });
                    }
                    Err(message) => {
                        result.failed_count += 1;
                        result.items.push(RemovalItemResult {
                            item_id: target.item_id,
                            success: false,
                            // A refused removal reads as a generic OS error; when
                            // the policy explains it, the text says so.
                            message: neati_platform::environment::describe_access_refusal(
                                environment,
                                Path::new(&target.path),
                                &message,
                            ),
                        });
                    }
                },
                Err(error) => {
                    result.skipped_count += 1;
                    result.items.push(RemovalItemResult {
                        item_id: target.item_id,
                        success: false,
                        message: error,
                    });
                }
            }
        }
        result
    }
}

/// Revalidates one reviewed target immediately before removal.
///
type OwnershipProbe<'a> =
    dyn Fn(&PlatformEnvironment, &Path, &Path) -> crate::models::ArtifactOwnershipEvidence + 'a;

fn probe_ownership(
    environment: &PlatformEnvironment,
    project: &Path,
    artifact: &Path,
) -> crate::models::ArtifactOwnershipEvidence {
    neati_platform::artifact_ownership::probe_artifact_ownership(
        environment,
        project,
        artifact,
        &AtomicBool::new(false),
    )
}

/// Scope, symlink components, identity, developer-artifact evidence, and the
/// app-related checks all run here, and the return value is the authority the
/// removal executor accepts, so a target that failed a check cannot reach the port.
fn validate_target<'a>(
    environment: &PlatformEnvironment,
    target: &'a RemovalTarget,
) -> Result<ApprovedRemovalTarget<'a>, String> {
    validate_target_with_probe(environment, target, &probe_ownership)
}

/// A project build output or dependency store is removed only while no
/// process has files open in it (#494, #504). Unknown refuses: the check must
/// prove the folder idle.
fn build_output_use_refusal(
    target: &RemovalTarget,
    open_files: &dyn neati_platform::open_files::OpenFileProbe,
) -> Result<(), String> {
    let RemovalScope::DeveloperArtifact { kind, .. } = &target.scope else {
        return Ok(());
    };
    if !crate::developer_artifacts::preselection::checks_use_before_removal(*kind) {
        return Ok(());
    }
    match crate::developer_artifacts::preselection::refusal_before_removal(
        open_files.observe(&target.path),
    ) {
        Some(reason) => Err(reason.into()),
        None => Ok(()),
    }
}

fn validate_target_with_probe<'a>(
    environment: &PlatformEnvironment,
    target: &'a RemovalTarget,
    ownership_probe: &OwnershipProbe<'_>,
) -> Result<ApprovedRemovalTarget<'a>, String> {
    match &target.scope {
        RemovalScope::LargeFile { .. } => {
            if !is_allowed_large_file_path(environment, &target.path) {
                return Err(
                    "Skipped because the file moved outside the approved Large Files scope."
                        .to_string(),
                );
            }
            let root = allowed_large_file_root(environment, &target.path).ok_or_else(|| {
                "Skipped because the file has no approved Large Files root.".to_string()
            })?;
            validate_no_symlink_components(&target.path, &root, environment)?;
        }
        RemovalScope::AppBundle => {
            let Some(root) = application_root_for_path(environment, &target.path) else {
                return Err("Skipped because the app moved outside Applications.".to_string());
            };
            validate_no_symlink_components(&target.path, &root, environment)?;
            if is_application_running(&target.path) {
                return Err("Skipped because the reviewed application is running.".to_string());
            }
        }
        RemovalScope::AppRelated => {
            if Blacklist::is_blacklisted_with(&target.path, environment) {
                return Err("Skipped because the path is protected by neati.".to_string());
            }
            let root = app_data_root_for_path(environment, &target.path).ok_or_else(|| {
                "Skipped because related data moved outside the approved Library scope.".to_string()
            })?;
            validate_no_symlink_components(&target.path, &root, environment)?;
        }
        RemovalScope::DeveloperArtifact {
            workspace_root,
            workspace_identity,
            project_root,
            project_identity,
            artifact_relative,
            marker_identities,
            kind,
            framework_fingerprint,
            framework_snapshot,
            stale_units,
        } => {
            // A trim names its exact units and nothing else does (#537).
            let trims = *kind == crate::models::DeveloperArtifactKind::CargoStaleUnits;
            if trims != !stale_units.is_empty()
                || stale_units.iter().any(|unit| {
                    crate::developer_artifacts::cargo_units::unit_kind(&unit.relative).is_none()
                })
            {
                return Err(
                    "Skipped because the reviewed build units do not match the plan.".into(),
                );
            }
            if crate::developer_artifacts::framework_generated_kind(*kind).is_some() {
                let snapshot = framework_snapshot
                    .as_ref()
                    .ok_or("A typed framework snapshot is missing; scan again.")?;
                if snapshot.path != target.path || snapshot.root != *project_root {
                    return Err(
                        "The framework snapshot is outside the reviewed target scope.".into(),
                    );
                }
            }
            validate_developer_artifact_target(
                environment,
                target,
                workspace_root,
                workspace_identity,
                project_root,
                project_identity,
                artifact_relative,
                marker_identities,
                *kind,
                framework_fingerprint.as_deref(),
                ownership_probe,
            )?;
        }
    }

    let current = identity_from_path(&target.path)
        .ok_or_else(|| "Skipped because the item disappeared or became a symlink.".to_string())?;
    if target.identity.is_unknown() || current.is_unknown() {
        return Err("Skipped because the item has an unverifiable zero identity.".to_string());
    }
    // A trim never removes its build folder, and every build changes that
    // folder's own times; it binds the same folder, and each unit carries its
    // own reviewed identity (#537).
    let trims = matches!(
        &target.scope,
        RemovalScope::DeveloperArtifact {
            kind: crate::models::DeveloperArtifactKind::CargoStaleUnits,
            ..
        }
    );
    let unchanged = if trims {
        current.entity() == target.identity.entity()
    } else {
        current == target.identity
    };
    if !unchanged {
        return Err("Skipped because the filesystem item changed after review.".to_string());
    }

    match &target.scope {
        RemovalScope::LargeFile { approved_parent } => {
            if target.path.parent() != Some(approved_parent.as_path()) {
                return Err(
                    "Skipped because the file moved outside the reviewed scope.".to_string()
                );
            }
            if target.path.is_dir() {
                return Err("Large Files only moves reviewed files, not directories.".to_string());
            }
        }
        RemovalScope::AppBundle => {
            if target.path.extension().and_then(|value| value.to_str()) != Some("app") {
                return Err(
                    "Skipped because the reviewed app bundle is no longer an app.".to_string(),
                );
            }
        }
        RemovalScope::AppRelated => {
            if !is_allowed_app_data_path(environment, &target.path) {
                return Err(
                    "Skipped because related data moved outside the approved Library scope."
                        .to_string(),
                );
            }
        }
        RemovalScope::DeveloperArtifact { .. } => {
            if !target.path.is_dir() {
                return Err(
                    "Skipped because the developer artifact is no longer a directory.".to_string(),
                );
            }
        }
    }
    Ok(ApprovedRemovalTarget::new(target))
}

#[allow(clippy::too_many_arguments)]
fn validate_developer_artifact_target(
    environment: &PlatformEnvironment,
    target: &RemovalTarget,
    workspace_root: &Path,
    workspace_identity: &ReviewedFileIdentity,
    project_root: &Path,
    project_identity: &ReviewedFileIdentity,
    artifact_relative: &Path,
    marker_identities: &[(PathBuf, ReviewedFileIdentity)],
    kind: DeveloperArtifactKind,
    framework_fingerprint: Option<&str>,
    ownership_probe: &OwnershipProbe<'_>,
) -> Result<(), String> {
    validate_developer_artifact_scope(
        environment,
        target,
        workspace_root,
        workspace_identity,
        project_root,
        project_identity,
        artifact_relative,
        marker_identities,
        kind,
    )?;
    let ownership = ownership_probe(environment, project_root, &target.path);
    if let Some(reason) = ownership.refusal_message() {
        return Err(reason.into());
    }
    if crate::developer_artifacts::framework_generated_kind(kind).is_some() {
        let expected =
            framework_fingerprint.ok_or("Generated framework evidence is missing; scan again.")?;
        let usage =
            neati_platform::temporary_storage::observe_temporary_use(environment, project_root);
        if usage.state != neati_core::domain::storage::TemporaryUsageState::NoUseDetected {
            return Err(
                "Framework project use is active or unknown; stop the owner and scan again.".into(),
            );
        }
        let current = crate::developer_artifacts::verify_framework_generated_contract(
            environment,
            project_root,
            &target.path,
            kind,
            &AtomicBool::new(false),
        )?;
        if current.as_deref() != Some(expected) {
            return Err("Generated framework contents changed after review; scan again.".into());
        }
    }
    // The probe can take several seconds. Rebind the reviewed roots and
    // markers after it, immediately before issuing the move authority.
    validate_developer_artifact_scope(
        environment,
        target,
        workspace_root,
        workspace_identity,
        project_root,
        project_identity,
        artifact_relative,
        marker_identities,
        kind,
    )
}

#[allow(clippy::too_many_arguments)]
fn validate_developer_artifact_scope(
    environment: &PlatformEnvironment,
    target: &RemovalTarget,
    workspace_root: &Path,
    workspace_identity: &ReviewedFileIdentity,
    project_root: &Path,
    project_identity: &ReviewedFileIdentity,
    artifact_relative: &Path,
    marker_identities: &[(PathBuf, ReviewedFileIdentity)],
    kind: DeveloperArtifactKind,
) -> Result<(), String> {
    if target.path == *workspace_root || target.path == *project_root {
        return Err(
            "Skipped because a project or workspace root is never a cleanup target.".to_string(),
        );
    }
    if Blacklist::is_blacklisted_with(target.path.as_path(), environment) {
        return Err("Skipped because the developer artifact is protected by neati.".to_string());
    }
    if !target.path.starts_with(workspace_root)
        || !project_root.starts_with(workspace_root)
        || !artifact_relative_is_allowed(artifact_relative, kind)
    {
        return Err("Skipped because the artifact moved outside its reviewed scope.".to_string());
    }
    validate_no_symlink_components(target.path.as_path(), workspace_root, environment)?;
    if !same_directory_identity(workspace_root, workspace_identity) {
        return Err("Skipped because the workspace changed after review.".to_string());
    }
    if !same_directory_identity(project_root, project_identity) {
        return Err("Skipped because the project marker scope changed after review.".to_string());
    }
    let expected_path = project_root.join(artifact_relative);
    if target.path != expected_path {
        return Err(
            "Skipped because the artifact path no longer matches its reviewed type.".to_string(),
        );
    }
    if marker_identities.is_empty() && kind != DeveloperArtifactKind::GoModuleCache {
        return Err("Skipped because project evidence is missing.".to_string());
    }
    // A Python tool cache may instead be evidenced by the standard cache tag
    // inside itself (#479); no other kind may self-certify.
    if kind != DeveloperArtifactKind::GoModuleCache
        && !marker_identities.iter().any(|(marker, _)| {
            marker.parent() == Some(project_root)
                || crate::developer_artifacts::is_inner_cache_tag(kind, &target.path, marker)
        })
    {
        return Err(
            "Skipped because no marker directly identifies the reviewed project root.".to_string(),
        );
    }
    for (marker, identity) in marker_identities {
        if !marker.starts_with(workspace_root)
            || identity_from_path(marker) != Some(identity.clone())
        {
            return Err("Skipped because project evidence changed after review.".to_string());
        }
    }
    if kind == DeveloperArtifactKind::GoModuleCache && target.path != project_root.join("pkg/mod") {
        return Err(
            "Skipped because the shared Go module cache is outside its explicit scope.".to_string(),
        );
    }
    Ok(())
}

fn same_directory_identity(path: &Path, expected: &ReviewedFileIdentity) -> bool {
    let Some(current) = identity_from_path(path) else {
        return false;
    };
    current.same_entity(expected) && path.is_dir()
}

/// The reviewed macOS application root containing `path`, when one does.
///
/// macOS keeps bundles in the environment's reviewed system root and in the
/// stated profile's own `Applications` folder; `/System/Applications` is not a
/// reviewed location. The literals stay macOS-only: another platform has no
/// application bundles to uninstall here.
fn application_root_for_path(environment: &PlatformEnvironment, path: &Path) -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let parent = path.parent()?;
    application_roots(environment)
        .into_iter()
        .find(|root| parent == root.as_path())
}

fn application_roots(environment: &PlatformEnvironment) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(system_root) = environment.program_files() {
        roots.push(system_root);
    }
    if let Some(home) = environment.user_home() {
        roots.push(home.join("Applications"));
    }
    roots
}

fn is_allowed_app_data_path(environment: &PlatformEnvironment, path: &Path) -> bool {
    app_data_root_for_path(environment, path).is_some()
}

/// The reviewed macOS profile-relative data root containing `path`, when one
/// does. The `Library/...` literals are macOS-only, and the profile they hang
/// off comes from the environment rather than the host.
fn app_data_root_for_path(environment: &PlatformEnvironment, path: &Path) -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let home = environment.user_home()?;
    const ROOTS: [&str; 10] = [
        "Library/Application Support",
        "Library/Caches",
        "Library/Logs",
        "Library/Preferences",
        "Library/Saved Application State",
        "Library/Containers",
        "Library/Group Containers",
        "Library/Application Scripts",
        "Library/HTTPStorages",
        "Library/WebKit",
    ];
    ROOTS
        .iter()
        .map(|root| home.join(root))
        .find(|root| path.parent() == Some(root.as_path()))
}

fn validate_no_symlink_components(
    path: &Path,
    root: &Path,
    environment: &neati_platform::PlatformEnvironment,
) -> Result<(), String> {
    SymlinkGuard::validate_no_symlink_ancestors(path, root, environment)
        .map_err(|_| "Skipped because the reviewed path contains a symbolic link.".to_string())
}

fn is_application_running(path: &Path) -> bool {
    // Fail closed: an application bundle that cannot be resolved is treated as
    // running so the pre-deletion check never removes an unverifiable app.
    let Ok(canonical) = path.canonicalize() else {
        return true;
    };
    let canonical = neati_platform::NativePlatformPaths::normalize_verbatim_path(&canonical);
    let mut system = System::new_all();
    system.refresh_processes(ProcessesToUpdate::All, true);
    system
        .processes()
        .values()
        .filter_map(|process| process.exe())
        .any(|executable| {
            #[cfg(target_os = "windows")]
            {
                neati_platform::NativePlatformPaths::windows_path_starts_with(
                    executable, &canonical,
                )
            }
            #[cfg(not(target_os = "windows"))]
            {
                executable.starts_with(&canonical)
            }
        })
}

fn unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    /// An executor whose pre-removal use check states an idle build folder,
    /// so removal verdicts never depend on how fast lsof answers (#494).
    fn idle_executor(backend: Arc<dyn neati_platform::RemovalBackend>) -> RemovalExecutor {
        RemovalExecutor::new(backend).with_open_file_probe(Arc::new(
            neati_platform::open_files::FixedOpenFileProbe(
                neati_platform::open_files::OpenFileState::Idle,
            ),
        ))
    }

    use super::*;
    use crate::models::FileIdentity;
    use neati_platform::description::KnownFolder;
    use neati_platform::path_algebra::PathFlavor;
    use neati_platform::paths::SimulatedPaths;
    use std::collections::HashMap;

    fn ownership_fixture() -> (
        tempfile::TempDir,
        PlatformEnvironment,
        DeveloperArtifactInventory,
    ) {
        artifact_fixture(|project| {
            std::fs::create_dir_all(project.join("target/assets")).unwrap();
            std::fs::write(project.join("Cargo.toml"), "[package]\nname='fixture'\n").unwrap();
            std::fs::write(project.join("target/assets/output.bin"), b"generated").unwrap();
        })
    }

    /// A workspace with one project laid out by `layout` and one artifact.
    fn artifact_fixture(
        layout: impl FnOnce(&Path),
    ) -> (
        tempfile::TempDir,
        PlatformEnvironment,
        DeveloperArtifactInventory,
    ) {
        let temp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(temp.path())
            .unwrap()
            .join("workspace");
        let project = root.join("project");
        layout(&project);
        std::fs::write(temp.path().join("outside-sentinel"), b"authored outside").unwrap();
        let git = if cfg!(windows) {
            PathBuf::from(r"C:\Program Files\Git\cmd\git.exe")
        } else {
            PathBuf::from("/usr/bin/git")
        };
        let environment = PlatformEnvironment::simulated(PathFlavor::current())
            .with_home(temp.path())
            .with_temp_dir(temp.path())
            .with_tool("git", git);
        let workspace = crate::developer_artifacts::DeveloperWorkspaceRecord {
            workspace: crate::models::DeveloperWorkspace {
                id: "fixture-workspace".into(),
                name: "Fixture".into(),
                display_path: root.to_string_lossy().into_owned(),
                path: root.to_string_lossy().into_owned(),
            },
            path: root.clone(),
            identity: identity_from_path(&root).unwrap(),
            created_at: unix_timestamp(),
            whole_home: false,
        };
        let inventory = crate::developer_artifacts::DeveloperArtifactScanner::scan_workspaces(
            &environment,
            &[workspace],
            crate::developer_artifacts::FolderAccess::NotGated,
            Arc::new(AtomicBool::new(false)),
            |_| {},
        )
        .unwrap();
        assert_eq!(inventory.records.len(), 1);
        assert_eq!(
            inventory.records.values().next().unwrap().artifact.status,
            DeveloperArtifactStatus::Complete
        );
        (temp, environment, inventory)
    }

    fn fixture_git(environment: &PlatformEnvironment, root: &Path, args: &[&str]) {
        let git = environment.tool("git").unwrap().path().unwrap();
        let output = std::process::Command::new(git)
            .current_dir(root)
            .args(["-c", "core.fsmonitor="])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn fresh_authored_content_at_planning_and_final_boundary_never_reaches_trash() {
        for mutation in [
            "tracked",
            "keypair",
            "git-directory",
            "git-file",
            "corrupt-repository",
        ] {
            let (temp, environment, inventory) = ownership_fixture();
            let record = inventory.records.values().next().unwrap();
            fixture_git(&environment, &record.project_root, &["init", "-q"]);
            fixture_git(
                &environment,
                &record.project_root,
                &["add", "--", "Cargo.toml"],
            );
            let ids = [record.artifact.id.clone()];
            let plan = RemovalPlanner::from_developer_artifacts(&environment, &inventory, &ids)
                .unwrap_or_else(|error| {
                    panic!(
                        "{mutation}: initial generated plan refused: {error}; fresh ownership: {:?}",
                        probe_ownership(&environment, &record.project_root, &record.path)
                    )
                });
            let root_identity = identity_from_path(&record.path).unwrap();
            match mutation {
                "tracked" => fixture_git(
                    &environment,
                    &record.project_root,
                    &["add", "--", "target/assets/output.bin"],
                ),
                "keypair" => {
                    std::fs::write(record.path.join("assets/example-keypair.json"), b"not read")
                        .unwrap()
                }
                "git-directory" => std::fs::create_dir(record.path.join("assets/.git")).unwrap(),
                "git-file" => {
                    std::fs::write(record.path.join("assets/.git"), "gitdir: /outside\n").unwrap()
                }
                "corrupt-repository" => std::fs::write(
                    record.project_root.join(".git/index"),
                    "malformed index metadata",
                )
                .unwrap(),
                _ => unreachable!(),
            }
            assert_eq!(
                identity_from_path(&record.path).unwrap(),
                root_identity,
                "descendant changes leave the root identity unchanged"
            );
            assert!(
                RemovalPlanner::from_developer_artifacts(&environment, &inventory, &ids).is_err(),
                "{mutation} must revoke planning authority"
            );
            let backend = Arc::new(neati_platform::MockRemovalBackend::new());
            let result = idle_executor(backend.clone()).execute(&environment, plan);
            assert_eq!(result.removed_count, 0, "{mutation}");
            assert_eq!(result.skipped_count, 1, "{mutation}");
            assert!(
                backend.removed().is_empty(),
                "{mutation} must not reach the Trash port"
            );
            assert_eq!(
                std::fs::read(temp.path().join("outside-sentinel")).unwrap(),
                b"authored outside"
            );
            assert!(record.path.join("assets/output.bin").is_file());
        }
    }

    #[test]
    fn ordinary_verified_generated_fixture_still_reaches_the_recording_trash_port() {
        let (_temp, environment, inventory) = ownership_fixture();
        let record = inventory.records.values().next().unwrap();
        let plan = RemovalPlanner::from_developer_artifacts(
            &environment,
            &inventory,
            std::slice::from_ref(&record.artifact.id),
        )
        .unwrap();
        let backend = Arc::new(neati_platform::MockRemovalBackend::new());
        let result = idle_executor(backend.clone()).execute(&environment, plan);
        assert_eq!(result.removed_count, 1);
        assert_eq!(backend.removed(), vec![record.path.clone()]);
    }

    #[test]
    fn a_build_output_is_removed_only_while_it_is_proven_idle() {
        use neati_platform::open_files::{FixedOpenFileProbe, OpenFileState};
        for (state, removed) in [
            (OpenFileState::Idle, true),
            (OpenFileState::InUse, false),
            (OpenFileState::Unknown, false),
        ] {
            let (_temp, environment, inventory) = ownership_fixture();
            let record = inventory.records.values().next().unwrap();
            assert_eq!(
                record.artifact.kind,
                crate::models::DeveloperArtifactKind::CargoTarget
            );
            let plan = RemovalPlanner::from_developer_artifacts(
                &environment,
                &inventory,
                std::slice::from_ref(&record.artifact.id),
            )
            .unwrap();
            let backend = Arc::new(neati_platform::MockRemovalBackend::new());
            let result = RemovalExecutor::new(backend.clone())
                .with_open_file_probe(Arc::new(FixedOpenFileProbe(state)))
                .execute(&environment, plan);
            assert_eq!(result.removed_count == 1, removed, "{state:?}");
            assert_eq!(backend.removed().is_empty(), !removed, "{state:?}");
            if !removed {
                assert!(
                    result.items[0].message.contains("this folder"),
                    "{state:?}: {}",
                    result.items[0].message
                );
                assert!(record.path.join("assets/output.bin").is_file());
            }
        }
    }

    #[test]
    fn a_dependency_store_is_removed_only_while_it_is_proven_idle() {
        use neati_platform::open_files::{FixedOpenFileProbe, OpenFileState};
        for (state, removed) in [
            (OpenFileState::Idle, true),
            (OpenFileState::InUse, false),
            (OpenFileState::Unknown, false),
        ] {
            let (_temp, environment, inventory) = artifact_fixture(|project| {
                std::fs::create_dir_all(project.join("node_modules/pkg")).unwrap();
                std::fs::write(project.join("package.json"), "{}").unwrap();
                std::fs::write(project.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
                std::fs::write(project.join("node_modules/pkg/index.js"), b"generated").unwrap();
            });
            let record = inventory.records.values().next().unwrap();
            assert_eq!(
                record.artifact.kind,
                crate::models::DeveloperArtifactKind::NodeModules
            );
            let plan = RemovalPlanner::from_developer_artifacts(
                &environment,
                &inventory,
                std::slice::from_ref(&record.artifact.id),
            )
            .unwrap();
            let backend = Arc::new(neati_platform::MockRemovalBackend::new());
            let result = RemovalExecutor::new(backend.clone())
                .with_open_file_probe(Arc::new(FixedOpenFileProbe(state)))
                .execute(&environment, plan);
            assert_eq!(result.removed_count == 1, removed, "{state:?}");
            assert_eq!(backend.removed().is_empty(), !removed, "{state:?}");
            if !removed {
                assert!(record.path.join("pkg/index.js").is_file(), "{state:?}");
            }
        }
    }

    #[test]
    fn replaced_project_during_probe_cannot_gain_the_old_plan_authority() {
        use neati_platform::RemovalBackend;
        let (temp, environment, inventory) = ownership_fixture();
        let record = inventory.records.values().next().unwrap();
        let plan = RemovalPlanner::from_developer_artifacts(
            &environment,
            &inventory,
            std::slice::from_ref(&record.artifact.id),
        )
        .unwrap();
        let backend = neati_platform::MockRemovalBackend::new();
        let old_project = temp.path().join("original-project");
        let result = RemovalExecutor::execute_with_probe(
            &environment,
            plan,
            |approved| {
                backend.remove_checked(approved.path(), approved.target.identity.entity(), &|_| {
                    validate_target_with_probe(&environment, approved.target, &probe_ownership)
                        .map(|_| ())
                })
            },
            &|_, project, _| {
                std::fs::rename(project, &old_project).unwrap();
                std::fs::create_dir_all(project.join("target/assets")).unwrap();
                std::fs::write(
                    project.join("Cargo.toml"),
                    "[package]\nname='replacement'\n",
                )
                .unwrap();
                std::fs::write(
                    project.join("target/assets/output.bin"),
                    b"replacement content",
                )
                .unwrap();
                crate::models::ArtifactOwnershipEvidence::VerifiedGenerated
            },
        );
        assert_eq!(result.removed_count, 0);
        assert!(backend.removed().is_empty());
        assert!(result.items[0]
            .message
            .contains("project marker scope changed"));
        assert_eq!(
            std::fs::read(old_project.join("target/assets/output.bin")).unwrap(),
            b"generated"
        );
    }

    #[test]
    fn framework_observations_cannot_be_forged_into_plans_or_final_move_authority() {
        let (_temp, environment, mut inventory) = ownership_fixture();
        let record = inventory.records.values().next().unwrap();
        let mut plan = RemovalPlanner::from_developer_artifacts(
            &environment,
            &inventory,
            std::slice::from_ref(&record.artifact.id),
        )
        .unwrap();
        let project = record.project_root.clone();
        let framework = project.join(".next");
        std::fs::create_dir(&framework).unwrap();
        std::fs::write(framework.join("generated.bin"), b"generated").unwrap();
        std::fs::write(
            project.join("package.json"),
            r#"{"dependencies":{"next":"16"}}"#,
        )
        .unwrap();
        let record = inventory.records.values_mut().next().unwrap();
        record.artifact.kind = DeveloperArtifactKind::NextOutput;
        record.artifact.status = DeveloperArtifactStatus::Complete; // deliberately forged
        record.path = framework.clone();
        record.identity = identity_from_path(&framework).unwrap();
        record.artifact_relative = PathBuf::from(".next");
        let selected_id = record.artifact.id.clone();
        assert!(
            RemovalPlanner::from_developer_artifacts(&environment, &inventory, &[selected_id])
                .is_err()
        );
        let target = &mut plan.targets[0];
        target.path = framework.clone();
        target.identity = identity_from_path(&framework).unwrap();
        if let RemovalScope::DeveloperArtifact {
            kind,
            artifact_relative,
            ..
        } = &mut target.scope
        {
            *kind = DeveloperArtifactKind::NextOutput;
            *artifact_relative = PathBuf::from(".next");
        }
        let backend = Arc::new(neati_platform::MockRemovalBackend::new());
        let result = idle_executor(backend.clone()).execute(&environment, plan);
        assert_eq!(result.removed_count, 0);
        assert!(backend.removed().is_empty());
        assert_eq!(
            std::fs::read(framework.join("generated.bin")).unwrap(),
            b"generated"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn verified_framework_subtree_binds_fingerprint_and_preserves_deployment_parent() {
        let (temp, environment, mut inventory) = ownership_fixture();
        let environment = environment
            .with_platform(crate::models::PlatformKind::Macos)
            .with_current_user_id(unsafe { libc::geteuid() });
        let record = inventory.records.values_mut().next().unwrap();
        let project = record.project_root.clone();
        let parent = project.join(".next");
        let cache = parent.join("cache/webpack");
        let writer = cache.join("client-development");
        std::fs::create_dir_all(&writer).unwrap();
        std::fs::write(
            parent.join("deployment-offline.html"),
            b"preserved deployment output",
        )
        .unwrap();
        let mut pack = 0x0163_7077u32.to_le_bytes().to_vec();
        pack.extend(1u32.to_le_bytes());
        pack.extend(4i32.to_le_bytes());
        pack.extend([1, 2, 3, 4]);
        std::fs::write(writer.join("index.pack"), &pack).unwrap();
        let manifest = project.join("package.json");
        std::fs::write(&manifest, r#"{"dependencies":{"next":"16"}}"#).unwrap();
        record.path = cache.clone();
        record.identity = identity_from_path(&cache).unwrap();
        record.artifact_relative = PathBuf::from(".next/cache/webpack");
        record.marker_identities = vec![(manifest.clone(), identity_from_path(&manifest).unwrap())];
        record.artifact.kind = DeveloperArtifactKind::NextWebpackCache;
        record.artifact.status = DeveloperArtifactStatus::Complete;
        let id = record.artifact.id.clone();
        let plan = RemovalPlanner::from_developer_artifacts(
            &environment,
            &inventory,
            std::slice::from_ref(&id),
        )
        .unwrap();
        let mut forged = plan.clone();
        if let RemovalScope::DeveloperArtifact {
            framework_fingerprint,
            ..
        } = &mut forged.targets[0].scope
        {
            *framework_fingerprint = None;
        }
        let backend = Arc::new(neati_platform::MockRemovalBackend::new());
        let refused = idle_executor(backend.clone()).execute(&environment, forged);
        assert_eq!(refused.removed_count, 0);
        assert!(backend.removed().is_empty());
        pack[15] = 9;
        std::fs::write(writer.join("index.pack"), &pack).unwrap();
        let changed = idle_executor(backend.clone()).execute(&environment, plan);
        assert_eq!(changed.removed_count, 0);
        assert!(changed.items[0].message.contains("changed"));
        assert!(backend.removed().is_empty());
        assert!(cache.exists());
        let fresh =
            RemovalPlanner::from_developer_artifacts(&environment, &inventory, &[id]).unwrap();
        let result = RemovalExecutor::execute_with(&environment, fresh, |approved| {
            assert_eq!(approved.path(), cache);
            std::fs::rename(approved.path(), temp.path().join("fixture-reviewed-cache"))
                .map_err(|error| error.to_string())
        });
        assert_eq!(result.removed_count, 1);
        assert!(!cache.exists());
        assert_eq!(
            std::fs::read(parent.join("deployment-offline.html")).unwrap(),
            b"preserved deployment output"
        );
    }
    use std::sync::Arc;

    /// A POSIX environment stating exactly the profile the test means.
    fn posix_environment(home: &Path) -> PlatformEnvironment {
        PlatformEnvironment::simulated(PathFlavor::Posix).with_roots(Arc::new(
            SimulatedPaths::new()
                .with_flavor(PathFlavor::Posix)
                .with_home(home)
                .with_program_files("/Applications"),
        ))
    }

    #[test]
    fn running_check_fails_closed_for_unresolvable_app_paths() {
        // The pre-deletion check must report "running" when the bundle cannot
        // be resolved instead of allowing deletion.
        assert!(is_application_running(std::path::Path::new(
            "/Applications/NeatiMissingApp_12345.app"
        )));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn personal_documents_are_not_app_data_scope() {
        let temp = tempfile::tempdir().unwrap();
        let environment = posix_environment(temp.path());

        assert!(!is_allowed_app_data_path(
            &environment,
            &temp.path().join("Documents/App Project")
        ));
        assert!(is_allowed_app_data_path(
            &environment,
            &temp.path().join("Library/Caches/com.example.app")
        ));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn app_bundle_must_be_a_direct_child_of_an_application_root() {
        let temp = tempfile::tempdir().unwrap();
        let environment = posix_environment(temp.path());
        assert!(
            application_root_for_path(&environment, Path::new("/Applications/Example.app"))
                .is_some()
        );
        assert!(application_root_for_path(
            &environment,
            Path::new("/Applications/Nested/Example.app")
        )
        .is_none());
        assert!(application_root_for_path(
            &environment,
            Path::new("/System/Applications/Mail.app")
        )
        .is_none());
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn macos_application_scopes_are_rejected_on_other_platforms() {
        let temp = tempfile::tempdir().unwrap();
        let environment = posix_environment(temp.path());
        for path in [
            "/Applications/Example.app",
            "/Applications/Nested/Example.app",
            "/System/Applications/Mail.app",
            "C:\\Program Files\\Example",
        ] {
            assert!(application_root_for_path(&environment, Path::new(path)).is_none());
            assert!(!is_allowed_app_data_path(&environment, Path::new(path)));
        }

        // A stated profile must not enable macOS scopes on another platform.
        assert!(application_root_for_path(
            &environment,
            &temp.path().join("Applications/Example.app")
        )
        .is_none());
        assert!(!is_allowed_app_data_path(
            &environment,
            &temp.path().join("Library/Caches/com.example.app")
        ));
        assert!(!is_allowed_app_data_path(
            &environment,
            &temp.path().join("Documents/App Project")
        ));
    }

    #[test]
    fn application_root_rejects_windows_paths() {
        let temp = tempfile::tempdir().unwrap();
        let environment = posix_environment(temp.path());
        assert!(
            application_root_for_path(&environment, Path::new("C:\\Program Files\\App")).is_none()
        );
        assert!(application_root_for_path(
            &environment,
            Path::new("C:\\Users\\test\\AppData\\Local\\Programs\\App")
        )
        .is_none());
    }

    #[test]
    fn windows_flavor_refuses_app_uninstall_with_a_reason() {
        let environment = PlatformEnvironment::simulated(PathFlavor::Windows).with_home(
            if PathFlavor::Windows.is_windows() {
                r"Z:\NeatiFixtureHome"
            } else {
                "/neati-fixture-home"
            },
        );
        let inspection = AppInspectionRecord {
            inspection: crate::models::AppUninstallInspection {
                inspection_id: "inspection".to_string(),
                app: crate::models::InstalledApp {
                    id: "app".to_string(),
                    name: "Example".to_string(),
                    bundle_id: Some("com.example.Editor".to_string()),
                    version: None,
                    display_path: "C:\\Program Files\\Example.app".to_string(),
                    executable_name: None,
                    logical_size: 0,
                    allocated_size: 0,
                    modified_at: None,
                    install_source: crate::models::AppInstallSource::ApplicationBundle,
                    is_running: false,
                    is_system_protected: false,
                    quality: crate::models::ObservationQuality::Fresh,
                    size_quality: crate::models::ObservationQuality::Fresh,
                    incomplete_reason: None,
                    skipped_entries: 0,
                },
                related_items: Vec::new(),
                incomplete: false,
                warnings: Vec::new(),
            },
            app_path: PathBuf::from("C:\\Program Files\\Example.app"),
            app_identity: ReviewedFileIdentity::new(FileIdentity::new(1, 1), 0, None),
            related: HashMap::new(),
            created_at: unix_timestamp(),
        };

        let error = RemovalPlanner::from_app_inspection(&environment, &inspection, &[])
            .expect_err("Windows has no app uninstall path");
        assert!(error.contains("not supported on Windows"));
    }

    #[test]
    fn unavailable_app_size_marks_the_trash_plan_as_a_lower_bound() {
        let temp = tempfile::tempdir().unwrap();
        let environment = posix_environment(temp.path());
        let inspection = AppInspectionRecord {
            inspection: crate::models::AppUninstallInspection {
                inspection_id: "inspection".to_string(),
                app: crate::models::InstalledApp {
                    id: "app".to_string(),
                    name: "Example".to_string(),
                    bundle_id: Some("com.example.Editor".to_string()),
                    version: None,
                    display_path: "/Applications/Example.app".to_string(),
                    executable_name: None,
                    logical_size: 0,
                    allocated_size: 0,
                    modified_at: None,
                    install_source: crate::models::AppInstallSource::ApplicationBundle,
                    is_running: false,
                    is_system_protected: false,
                    quality: crate::models::ObservationQuality::Partial,
                    size_quality: crate::models::ObservationQuality::Unavailable,
                    incomplete_reason: Some("bundle size unavailable".to_string()),
                    skipped_entries: 1,
                },
                related_items: Vec::new(),
                incomplete: true,
                warnings: vec!["bundle size unavailable".to_string()],
            },
            app_path: PathBuf::from("/Applications/Example.app"),
            app_identity: ReviewedFileIdentity::new(FileIdentity::new(1, 1), 0, None),
            related: HashMap::new(),
            created_at: unix_timestamp(),
        };

        let plan = RemovalPlanner::from_app_inspection(&environment, &inspection, &[]).unwrap();
        assert!(plan.preview(300).size_is_lower_bound);
    }

    #[test]
    fn large_file_planner_rejects_forged_item_ids() {
        let inventory = LargeFileInventory {
            scan_id: "scan-1".to_string(),
            records: HashMap::new(),
            created_at: unix_timestamp(),
            entries_scanned: 0,
            skipped_entries: 0,
            truncated: false,
        };
        let error = RemovalPlanner::from_large_files(&inventory, &["forged".to_string()])
            .expect_err("unknown frontend ids must be rejected");
        assert!(error.contains("inventory changed"));
    }

    #[test]
    fn large_file_planner_deduplicates_frontend_ids() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("large.bin");
        std::fs::write(&path, [1, 2, 3]).unwrap();
        let item = crate::models::LargeFileItem {
            id: "item".to_string(),
            name: "large.bin".to_string(),
            display_parent: temp.path().to_string_lossy().to_string(),
            logical_size: 3,
            allocated_size: 3,
            modified_at: None,
            kind: crate::models::LargeFileKind::Other,
            extension: Some("bin".to_string()),
        };
        let record = crate::large_files::LargeFileRecord {
            item,
            path: path.clone(),
            identity: identity_from_path(&path).unwrap(),
        };
        let inventory = LargeFileInventory {
            scan_id: "scan-1".to_string(),
            records: HashMap::from([("item".to_string(), record)]),
            created_at: unix_timestamp(),
            entries_scanned: 1,
            skipped_entries: 0,
            truncated: false,
        };

        let plan =
            RemovalPlanner::from_large_files(&inventory, &["item".to_string(), "item".to_string()])
                .unwrap();
        assert_eq!(plan.targets.len(), 1);
    }

    #[test]
    fn developer_artifact_planner_accepts_complete_and_partial_opaque_candidates() {
        let temp = tempfile::tempdir().unwrap();
        let environment = PlatformEnvironment::simulated(PathFlavor::current())
            .with_home(temp.path())
            .with_temp_dir(temp.path());
        let workspace = temp.path().join("workspace");
        let project = workspace.join("project");
        let target = project.join("target");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(project.join("Cargo.toml"), "[package]\nname='demo'\n").unwrap();
        let workspace_identity = identity_from_path(&workspace).unwrap();
        let project_identity = identity_from_path(&project).unwrap();
        let target_identity = identity_from_path(&target).unwrap();
        let marker = project.join("Cargo.toml");
        let marker_identity = identity_from_path(&marker).unwrap();
        let artifact = crate::models::DeveloperArtifact {
            id: "artifact".to_string(),
            workspace_id: "workspace-id".to_string(),
            project_name: "project".to_string(),
            ecosystem: crate::models::DeveloperEcosystem::Rust,
            kind: crate::models::DeveloperArtifactKind::CargoTarget,
            path: target.to_string_lossy().into_owned(),
            logical_bytes: 1,
            allocated_bytes: 1,
            file_count: 0,
            newest_mtime: None,
            rebuild_hint: Some("cargo build".to_string()),
            evidence: vec!["Cargo.toml".to_string()],
            ownership: crate::models::ArtifactOwnershipEvidence::VerifiedGenerated,
            status: crate::models::DeveloperArtifactStatus::Complete,
            incomplete_reason: None,
            selected_by_default: false,
            project_last_activity: None,
            clean_inclusion: crate::models::CleanInclusion::NotOffered,
        };
        let record = crate::developer_artifacts::DeveloperArtifactRecord {
            artifact,
            path: target,
            identity: target_identity,
            workspace_path: workspace,
            workspace_identity,
            project_root: project,
            project_identity,
            artifact_relative: PathBuf::from("target"),
            marker_identities: vec![(marker, marker_identity)],
            stale_units: Vec::new(),
        };
        let inventory = DeveloperArtifactInventory {
            rules: crate::models::CleanupRules::default(),
            scan_id: "developer-scan".to_string(),
            records: HashMap::from([("artifact".to_string(), record)]),
            workspace_ids: vec!["workspace-id".to_string()],
            created_at: unix_timestamp(),
            discovered_count: 1,
            measured_count: 1,
            skipped_entries: 0,
            cancelled: false,
            truncated: false,
            uninspected: Vec::new(),
        };
        let plan = RemovalPlanner::from_developer_artifacts(
            &environment,
            &inventory,
            &["artifact".to_string(), "artifact".to_string()],
        )
        .unwrap();
        assert_eq!(plan.targets.len(), 1);
        assert!(RemovalPlanner::from_developer_artifacts(
            &environment,
            &inventory,
            &["forged".to_string()]
        )
        .is_err());

        let mut partial_inventory = inventory.clone();
        {
            let partial = partial_inventory.records.get_mut("artifact").unwrap();
            partial.artifact.status = crate::models::DeveloperArtifactStatus::MeasurementIncomplete;
            partial.artifact.incomplete_reason =
                Some("Some entries could not be measured.".to_string());
        }
        assert!(RemovalPlanner::from_developer_artifacts(
            &environment,
            &partial_inventory,
            &["artifact".to_string()]
        )
        .is_ok());

        partial_inventory
            .records
            .get_mut("artifact")
            .unwrap()
            .artifact
            .status = crate::models::DeveloperArtifactStatus::SafetyBlocked;
        assert!(RemovalPlanner::from_developer_artifacts(
            &environment,
            &partial_inventory,
            &["artifact".to_string()]
        )
        .is_err());

        partial_inventory.cancelled = true;
        assert!(RemovalPlanner::from_developer_artifacts(
            &environment,
            &partial_inventory,
            &["artifact".to_string()]
        )
        .is_err());
    }

    #[test]
    fn developer_artifact_execution_rejects_removed_project_evidence() {
        let temp = tempfile::tempdir().unwrap();
        let environment = PlatformEnvironment::simulated(PathFlavor::current())
            .with_home(if PathFlavor::current().is_windows() {
                r"Z:\NeatiFixtureHome"
            } else {
                "/neati-fixture-home"
            })
            .with_temp_dir(temp.path());
        let workspace = temp.path().join("workspace");
        let project = workspace.join("project");
        let target = project.join("target");
        std::fs::create_dir_all(&target).unwrap();
        let marker = project.join("Cargo.toml");
        std::fs::write(&marker, "[package]\nname='demo'\n").unwrap();
        let marker_identity = identity_from_path(&marker).unwrap();
        let record = crate::developer_artifacts::DeveloperArtifactRecord {
            artifact: crate::models::DeveloperArtifact {
                id: "artifact".to_string(),
                workspace_id: "workspace-id".to_string(),
                project_name: "project".to_string(),
                ecosystem: crate::models::DeveloperEcosystem::Rust,
                kind: crate::models::DeveloperArtifactKind::CargoTarget,
                path: target.to_string_lossy().into_owned(),
                logical_bytes: 1,
                allocated_bytes: 1,
                file_count: 0,
                newest_mtime: None,
                rebuild_hint: Some("cargo build".to_string()),
                evidence: vec!["Cargo.toml".to_string()],
                ownership: crate::models::ArtifactOwnershipEvidence::VerifiedGenerated,
                status: crate::models::DeveloperArtifactStatus::Complete,
                incomplete_reason: None,
                selected_by_default: false,
                project_last_activity: None,
                clean_inclusion: crate::models::CleanInclusion::NotOffered,
            },
            path: target.clone(),
            identity: identity_from_path(&target).unwrap(),
            workspace_path: workspace.clone(),
            workspace_identity: identity_from_path(&workspace).unwrap(),
            project_root: project.clone(),
            project_identity: identity_from_path(&project).unwrap(),
            artifact_relative: PathBuf::from("target"),
            marker_identities: vec![(marker.clone(), marker_identity)],
            stale_units: Vec::new(),
        };
        let inventory = DeveloperArtifactInventory {
            rules: crate::models::CleanupRules::default(),
            scan_id: "developer-scan".to_string(),
            records: HashMap::from([("artifact".to_string(), record)]),
            workspace_ids: vec!["workspace-id".to_string()],
            created_at: unix_timestamp(),
            discovered_count: 1,
            measured_count: 1,
            skipped_entries: 0,
            cancelled: false,
            truncated: false,
            uninspected: Vec::new(),
        };
        let plan = RemovalPlanner::from_developer_artifacts(
            &environment,
            &inventory,
            &["artifact".to_string()],
        )
        .unwrap();
        std::fs::remove_file(marker).unwrap();
        let mut move_attempts = 0;

        let result = RemovalExecutor::execute_with(&environment, plan, |_| {
            move_attempts += 1;
            Ok(())
        });
        assert_eq!(move_attempts, 0);
        assert_eq!(result.skipped_count, 1);
        assert!(result.items[0].message.contains("project"));
    }

    #[test]
    fn rust_cleanup_moves_only_target_when_project_is_the_selected_workspace() {
        let temp = tempfile::tempdir().unwrap();
        let environment = PlatformEnvironment::simulated(PathFlavor::current())
            .with_home(if PathFlavor::current().is_windows() {
                r"Z:\NeatiFixtureHome"
            } else {
                "/neati-fixture-home"
            })
            .with_temp_dir(temp.path());
        let project = temp.path().join("rust-project");
        let source = project.join("src/lib.rs");
        let target = project.join("target");
        let marker = project.join("Cargo.toml");
        let trashed = temp.path().join("trashed-target");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, "pub fn source_stays() {}\n").unwrap();
        std::fs::write(&marker, "[package]\nname='demo'\n").unwrap();
        std::fs::write(target.join("output.bin"), [1u8, 2, 3]).unwrap();

        let record = crate::developer_artifacts::DeveloperArtifactRecord {
            artifact: crate::models::DeveloperArtifact {
                id: "artifact".to_string(),
                workspace_id: "workspace-id".to_string(),
                project_name: "rust-project".to_string(),
                ecosystem: crate::models::DeveloperEcosystem::Rust,
                kind: crate::models::DeveloperArtifactKind::CargoTarget,
                path: target.to_string_lossy().into_owned(),
                logical_bytes: 3,
                allocated_bytes: 4096,
                file_count: 1,
                newest_mtime: None,
                rebuild_hint: Some("cargo build".to_string()),
                evidence: vec!["Cargo.toml".to_string()],
                ownership: crate::models::ArtifactOwnershipEvidence::VerifiedGenerated,
                status: crate::models::DeveloperArtifactStatus::Complete,
                incomplete_reason: None,
                selected_by_default: false,
                project_last_activity: None,
                clean_inclusion: crate::models::CleanInclusion::NotOffered,
            },
            path: target.clone(),
            identity: identity_from_path(&target).unwrap(),
            workspace_path: project.clone(),
            workspace_identity: identity_from_path(&project).unwrap(),
            project_root: project.clone(),
            project_identity: identity_from_path(&project).unwrap(),
            artifact_relative: PathBuf::from("target"),
            marker_identities: vec![(marker.clone(), identity_from_path(&marker).unwrap())],
            stale_units: Vec::new(),
        };
        let inventory = DeveloperArtifactInventory {
            rules: crate::models::CleanupRules::default(),
            scan_id: "developer-scan".to_string(),
            records: HashMap::from([("artifact".to_string(), record)]),
            workspace_ids: vec!["workspace-id".to_string()],
            created_at: unix_timestamp(),
            discovered_count: 1,
            measured_count: 1,
            skipped_entries: 0,
            cancelled: false,
            truncated: false,
            uninspected: Vec::new(),
        };
        let plan = RemovalPlanner::from_developer_artifacts(
            &environment,
            &inventory,
            &["artifact".to_string()],
        )
        .unwrap();

        let result = RemovalExecutor::execute_with(&environment, plan, |approved| {
            assert_eq!(approved.path(), target);
            std::fs::rename(approved.path(), &trashed).map_err(|error| error.to_string())
        });

        assert_eq!(result.removed_count, 1);
        assert!(!target.exists());
        assert!(trashed.join("output.bin").is_file());
        assert!(marker.is_file());
        assert!(source.is_file());
        assert!(project.is_dir());
    }

    #[test]
    fn large_file_trash_scope_comes_from_the_stated_environment() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("profile");
        let documents = home.join("Documents");
        std::fs::create_dir_all(&documents).unwrap();
        let file = documents.join("large-video.mov");
        std::fs::write(&file, b"video").unwrap();
        let target = RemovalTarget {
            item_id: "item".to_string(),
            path: file.clone(),
            identity: identity_from_path(&file).unwrap(),
            logical_size: 5,
            allocated_size: 5,
            size_is_lower_bound: false,
            scope: RemovalScope::LargeFile {
                approved_parent: documents.clone(),
            },
        };

        // The fixture paths come from `tempfile`, so they follow the host's
        // separator rules; stating the host flavor keeps the test about the
        // scope decision rather than about path spelling.
        let stated = PlatformEnvironment::simulated(PathFlavor::current())
            .with_home(&home)
            .with_known_folder(KnownFolder::Documents, documents.clone());
        assert!(is_allowed_large_file_path(&stated, &file));
        assert!(!is_allowed_large_file_path(
            &stated,
            &documents.join("project/.git/objects/pack.bin")
        ));
        assert!(validate_target(&stated, &target).is_ok());

        // The literal profile spelling is not an approved scope once the
        // platform states the real folder, and then nothing may be deleted.
        let unstated = PlatformEnvironment::simulated(PathFlavor::current()).with_home(&home);
        assert!(!is_allowed_large_file_path(&unstated, &file));
        let error = validate_target(&unstated, &target).unwrap_err();
        assert!(error.contains("Large Files scope"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn reviewed_targets_reject_symlinked_parent_components() {
        let temp = tempfile::tempdir().unwrap();
        let trusted_root = temp.path().join("trusted");
        let outside = temp.path().join("outside");
        std::fs::create_dir_all(&trusted_root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, trusted_root.join("redirect")).unwrap();
        let target = trusted_root.join("redirect/file.bin");

        let environment = PlatformEnvironment::native();
        let error =
            validate_no_symlink_components(&target, &trusted_root, &environment).unwrap_err();
        assert!(error.contains("symbolic link"));
    }

    #[test]
    fn app_related_items_are_skipped_when_the_app_bundle_cannot_move() {
        let missing = PathBuf::from("/Applications/Missing Example.app");
        let identity = ReviewedFileIdentity::new(FileIdentity::new(1, 1), 0, None);
        let plan = RemovalPlan {
            id: Uuid::new_v4(),
            created_at: unix_timestamp(),
            inventory_id: "inspection".to_string(),
            targets: vec![
                RemovalTarget {
                    item_id: "app".to_string(),
                    path: missing,
                    identity: identity.clone(),
                    logical_size: 0,
                    allocated_size: 0,
                    size_is_lower_bound: false,
                    scope: RemovalScope::AppBundle,
                },
                RemovalTarget {
                    item_id: "related".to_string(),
                    path: PathBuf::from("/unused"),
                    identity,
                    logical_size: 0,
                    allocated_size: 0,
                    size_is_lower_bound: false,
                    scope: RemovalScope::AppRelated,
                },
            ],
        };
        let environment = PlatformEnvironment::simulated(PathFlavor::Posix).with_home(
            if PathFlavor::Posix.is_windows() {
                r"Z:\NeatiFixtureHome"
            } else {
                "/neati-fixture-home"
            },
        );
        let mut move_attempts = 0;
        let result = RemovalExecutor::execute_with(&environment, plan, |_| {
            move_attempts += 1;
            Ok(())
        });

        assert_eq!(move_attempts, 0);
        assert_eq!(result.skipped_count, 2);
        assert!(result.items[1]
            .message
            .contains("app bundle was not permanently removed"));
    }

    #[test]
    fn a_reviewed_target_that_changed_after_review_is_refused_before_the_move() {
        let dir = tempfile::tempdir().unwrap();
        let documents = dir.path().join("Documents");
        std::fs::create_dir_all(&documents).unwrap();
        let reviewed = documents.join("archive.zip");
        std::fs::write(&reviewed, vec![1u8; 32]).unwrap();

        let environment = PlatformEnvironment::simulated(PathFlavor::current())
            .with_home(dir.path())
            .with_known_folder(KnownFolder::Documents, &documents);

        // The reviewed identity is a fresh capture taken at review time, then
        // the item is replaced underneath it the way another process would.
        let captured = identity_from_path(&reviewed).unwrap();
        std::fs::write(&reviewed, vec![2u8; 64]).unwrap();

        let item = RemovalTarget {
            item_id: "file".to_string(),
            path: reviewed.clone(),
            identity: captured,
            logical_size: 32,
            allocated_size: 32,
            size_is_lower_bound: false,
            scope: RemovalScope::LargeFile {
                approved_parent: documents.clone(),
            },
        };

        let mut move_attempts = 0;
        let result = RemovalExecutor::execute_with(
            &environment,
            RemovalPlan {
                id: Uuid::new_v4(),
                created_at: unix_timestamp(),
                inventory_id: "inventory".to_string(),
                targets: vec![item],
            },
            |_| {
                move_attempts += 1;
                Ok(())
            },
        );

        assert_eq!(
            move_attempts, 0,
            "a target whose identity changed must not reach the Trash adapter"
        );
        assert_eq!(result.skipped_count, 1);
        assert_eq!(result.removed_count, 0);
        assert!(
            result.items[0].message.contains("changed after review"),
            "unexpected message: {}",
            result.items[0].message
        );
    }

    #[test]
    fn zero_identity_fails_verification() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().join("workspace");
        let project = workspace.join("project");
        let target = project.join("target");
        std::fs::create_dir_all(&target).unwrap();
        let marker = project.join("Cargo.toml");
        std::fs::write(&marker, "[package]\nname='demo'\n").unwrap();

        let workspace_identity = identity_from_path(&workspace).unwrap();
        let project_identity = identity_from_path(&project).unwrap();
        let marker_identity = identity_from_path(&marker).unwrap();

        let target_item = RemovalTarget {
            item_id: "artifact".to_string(),
            path: target,
            identity: ReviewedFileIdentity::new(FileIdentity::new(0, 0), 7, None),
            logical_size: 7,
            allocated_size: 7,
            size_is_lower_bound: false,
            scope: RemovalScope::DeveloperArtifact {
                workspace_root: workspace,
                workspace_identity,
                project_root: project,
                project_identity: Box::new(project_identity),
                artifact_relative: PathBuf::from("target"),
                marker_identities: vec![(marker, marker_identity)],
                kind: DeveloperArtifactKind::CargoTarget,
                framework_fingerprint: None,
                framework_snapshot: None,
                stale_units: Vec::new(),
            },
        };
        let environment = PlatformEnvironment::simulated(PathFlavor::current())
            .with_home(if PathFlavor::current().is_windows() {
                r"Z:\NeatiFixtureHome"
            } else {
                "/neati-fixture-home"
            })
            .with_temp_dir(dir.path());
        let err = validate_target(&environment, &target_item).unwrap_err();
        assert!(
            err.contains("zero identity"),
            "Expected zero identity rejection, got: {}",
            err
        );
    }

    #[test]
    fn the_shared_plan_store_expires_reviewed_removal_plans_at_the_boundary() {
        use crate::services::{PlanLifecycle, PlanStore};

        let store: PlanStore<RemovalPlan> = PlanStore::new(PlanLifecycle::trash());
        let ttl = store.ttl_seconds();
        let now = unix_timestamp();
        let fresh = RemovalPlan {
            id: Uuid::new_v4(),
            created_at: now - (ttl - 1),
            inventory_id: "test".to_string(),
            targets: vec![],
        };
        let stale = RemovalPlan {
            id: Uuid::new_v4(),
            created_at: now - ttl,
            inventory_id: "test".to_string(),
            targets: vec![],
        };

        let fresh_id = fresh.id;
        let stale_id = stale.id;
        // The window the interface advertises is the window that is enforced,
        // so a review cannot expire earlier or later than the user was told.
        let preview = RemovalPlan {
            id: Uuid::new_v4(),
            created_at: now,
            inventory_id: "test".to_string(),
            targets: vec![],
        }
        .preview(ttl);
        assert_eq!(preview.expires_at, now + ttl);

        store.insert(fresh, now).unwrap();
        store.insert(stale, now).unwrap();

        assert!(store.take_valid(fresh_id, now).is_ok());
        let refused = store
            .take_valid(stale_id, now)
            .expect_err("a plan at its TTL boundary is expired");
        assert!(
            refused.to_string().contains("Trash plan expired"),
            "unexpected message: {refused}"
        );
    }

    #[test]
    fn the_shared_plan_store_caps_reviewed_removal_plans_and_evicts_the_oldest() {
        use crate::services::{PlanLifecycle, PlanStore};

        let store: PlanStore<RemovalPlan> = PlanStore::new(PlanLifecycle::trash());
        let now = unix_timestamp();
        let mut ids = Vec::new();
        for i in 0..65 {
            let plan = RemovalPlan {
                id: Uuid::new_v4(),
                created_at: now + i,
                inventory_id: format!("inv-{i}"),
                targets: vec![],
            };
            ids.push(plan.id);
            store.insert(plan, now + i).unwrap();
        }

        // Nothing was consumed, and the store evicted exactly the oldest plan:
        // the newest 64 are still takeable and the first is gone.
        assert!(
            store.take_valid(ids[0], now + 65).is_err(),
            "the oldest plan is the one evicted at capacity"
        );
        assert!(store.take_valid(ids[64], now + 65).is_ok());
        assert!(store.take_valid(ids[1], now + 65).is_ok());
    }

    #[test]
    fn trash_plan_preview_and_result_reflect_size_is_lower_bound() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("profile");
        let documents = home.join("Documents");
        std::fs::create_dir_all(&documents).unwrap();
        let file1 = documents.join("video1.mov");
        let file2 = documents.join("video2.mov");
        std::fs::write(&file1, b"vid1").unwrap();
        std::fs::write(&file2, b"vid2").unwrap();

        let environment = PlatformEnvironment::simulated(PathFlavor::current())
            .with_home(&home)
            .with_known_folder(KnownFolder::Documents, documents.clone());

        let plan = RemovalPlan {
            id: Uuid::new_v4(),
            created_at: unix_timestamp(),
            inventory_id: "test".to_string(),
            targets: vec![
                RemovalTarget {
                    item_id: "target1".to_string(),
                    path: file1.clone(),
                    identity: identity_from_path(&file1).unwrap(),
                    logical_size: 4,
                    allocated_size: 4,
                    size_is_lower_bound: false,
                    scope: RemovalScope::LargeFile {
                        approved_parent: documents.clone(),
                    },
                },
                RemovalTarget {
                    item_id: "target2".to_string(),
                    path: file2.clone(),
                    identity: identity_from_path(&file2).unwrap(),
                    logical_size: 4,
                    allocated_size: 4,
                    size_is_lower_bound: true,
                    scope: RemovalScope::LargeFile {
                        approved_parent: documents.clone(),
                    },
                },
            ],
        };

        let preview = plan.preview(300);
        assert!(preview.size_is_lower_bound);

        // If only target1 moves:
        let single_target_plan = RemovalPlan {
            id: Uuid::new_v4(),
            created_at: unix_timestamp(),
            inventory_id: "test".to_string(),
            targets: vec![plan.targets[0].clone()],
        };
        let res1 = RemovalExecutor::execute_with(&environment, single_target_plan, |_| Ok(()));
        assert!(!res1.size_is_lower_bound);
        assert_eq!(res1.removed_count, 1);

        // If target2 moves:
        let lower_target_plan = RemovalPlan {
            id: Uuid::new_v4(),
            created_at: unix_timestamp(),
            inventory_id: "test".to_string(),
            targets: vec![plan.targets[1].clone()],
        };
        let res2 = RemovalExecutor::execute_with(&environment, lower_target_plan, |_| Ok(()));
        assert!(res2.size_is_lower_bound);
        assert_eq!(res2.removed_count, 1);
    }

    #[test]
    fn removal_executor_can_use_mock_removal_backend() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("profile");
        let documents = home.join("Documents");
        std::fs::create_dir_all(&documents).unwrap();
        let file = documents.join("video.mov");
        std::fs::write(&file, b"video data").unwrap();

        let environment = PlatformEnvironment::simulated(PathFlavor::current())
            .with_home(&home)
            .with_known_folder(KnownFolder::Documents, documents.clone());

        let plan = RemovalPlan {
            id: Uuid::new_v4(),
            created_at: unix_timestamp(),
            inventory_id: "test".to_string(),
            targets: vec![RemovalTarget {
                item_id: "target1".to_string(),
                path: file.clone(),
                identity: identity_from_path(&file).unwrap(),
                logical_size: 10,
                allocated_size: 10,
                size_is_lower_bound: false,
                scope: RemovalScope::LargeFile {
                    approved_parent: documents,
                },
            }],
        };

        let mock_backend = Arc::new(neati_platform::MockRemovalBackend::new());
        let executor = idle_executor(mock_backend.clone());
        let result = executor.execute(&environment, plan);
        assert_eq!(result.removed_count, 1);
        assert_eq!(result.failed_count, 0);
        assert_eq!(mock_backend.removed(), vec![file]);
    }
    #[test]
    fn native_reviewed_file_removal_deletes_only_the_selected_file() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap().join("profile");
        let documents = home.join("Documents");
        std::fs::create_dir_all(&documents).unwrap();
        let file = documents.join("video.mov");
        let sibling = documents.join("source.txt");
        std::fs::write(&file, b"video data").unwrap();
        std::fs::write(&sibling, b"source remains").unwrap();
        let environment = PlatformEnvironment::simulated(PathFlavor::current())
            .with_home(&home)
            .with_known_folder(KnownFolder::Documents, documents.clone());
        let plan = RemovalPlan {
            id: Uuid::new_v4(),
            created_at: unix_timestamp(),
            inventory_id: "fixture".into(),
            targets: vec![RemovalTarget {
                item_id: "selected".into(),
                path: file.clone(),
                identity: identity_from_path(&file).unwrap(),
                logical_size: 10,
                allocated_size: 10,
                size_is_lower_bound: false,
                scope: RemovalScope::LargeFile {
                    approved_parent: documents,
                },
            }],
        };
        let result = idle_executor(Arc::new(neati_platform::NativeRemovalBackend))
            .execute(&environment, plan);
        assert_eq!(result.removed_count, 1);
        assert_eq!(result.failed_count, 0);
        assert!(!file.exists());
        assert_eq!(std::fs::read(sibling).unwrap(), b"source remains");
        assert_eq!(
            std::fs::read_dir(home.join("Documents")).unwrap().count(),
            1
        );
    }
}
