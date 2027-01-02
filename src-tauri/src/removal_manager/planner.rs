//! Turning a reviewed selection into a one-shot removal plan.

use super::*;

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
            chosen_by: None,
            left_out: Vec::new(),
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
            chosen_by: None,
            left_out: Vec::new(),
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
        let mut left_out = Vec::new();
        let mut chosen: Vec<&Path> = Vec::with_capacity(selected_ids.len());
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
            if chosen
                .iter()
                .any(|prior| prior.starts_with(&record.path) || record.path.starts_with(prior))
            {
                return Err("A whole artifact and its child overlap. Select one removal scope per directory.".into());
            }
            chosen.push(&record.path);
            match artifact_target(environment, record) {
                Ok(target) => targets.push(target),
                // Somebody works in this project. The other folders are still
                // what was chosen, so only this one stays.
                Err(stays) => left_out.push(stays),
            }
        }
        // With every folder left out the plan removes nothing, and its result
        // still says why for each of them.
        Ok(RemovalPlan {
            id: Uuid::new_v4(),
            created_at: unix_timestamp(),
            inventory_id: inventory.scan_id.clone(),
            targets,
            chosen_by: None,
            left_out,
        })
    }
}

/// One chosen folder as it is now, or why the plan leaves it out.
fn artifact_target(
    environment: &PlatformEnvironment,
    record: &DeveloperArtifactRecord,
) -> Result<RemovalTarget, RemovalItemResult> {
    let item_id = record.artifact.id.clone();
    if went_away(&record.path, &record.project_root) {
        return Err(RemovalItemResult::gone(item_id));
    }
    described_target(environment, record)
        .and_then(|target| {
            validate_target(environment, &target)?;
            Ok(target)
        })
        .map_err(|message| RemovalItemResult {
            item_id,
            status: CleanStatus::Skipped,
            message,
            already_gone: false,
        })
}

/// Preparation re-derives ownership and scope rather than trusting a discovery
/// verdict or a complete byte measurement.
fn described_target(
    environment: &PlatformEnvironment,
    record: &DeveloperArtifactRecord,
) -> Result<RemovalTarget, String> {
    let kind = record.artifact.kind;
    let framework_fingerprint = crate::developer_artifacts::verify_framework_generated_contract(
        environment,
        &record.project_root,
        &record.path,
        kind,
        &AtomicBool::new(false),
    )?;
    let framework_snapshot = crate::developer_artifacts::framework_generated_kind(kind)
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
        .map(Box::new);
    Ok(RemovalTarget {
        item_id: record.artifact.id.clone(),
        path: record.path.clone(),
        identity: record.identity.clone(),
        logical_size: record.artifact.logical_bytes,
        allocated_size: record.artifact.allocated_bytes,
        size_is_lower_bound: record.artifact.status
            == DeveloperArtifactStatus::MeasurementIncomplete,
        scope: RemovalScope::DeveloperArtifact {
            workspace_root: record.workspace_path.clone(),
            workspace_identity: Box::new(record.workspace_identity.clone()),
            project_root: record.project_root.clone(),
            project_identity: Box::new(record.project_identity.clone()),
            artifact_relative: record.artifact_relative.clone(),
            marker_identities: record.marker_identities.clone(),
            kind,
            framework_fingerprint,
            framework_snapshot,
            stale_units: record.stale_units.clone(),
            by_hand: record.by_hand.clone(),
        },
    })
}
