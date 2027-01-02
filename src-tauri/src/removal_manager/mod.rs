//! Reviewed permanent removal: a selection becomes a one-shot plan
//! (`planner`), each target is checked again right before it goes
//! (`validate`), and only `executor` holds the removal backend.

use crate::applications::AppInspectionRecord;
use crate::developer_artifacts::artifact_relative_is_allowed;
use crate::developer_artifacts::{DeveloperArtifactInventory, DeveloperArtifactRecord};
use crate::large_files::{
    allowed_large_file_root, identity_from_path, is_allowed_large_file_path, LargeFileInventory,
};
use crate::models::{
    CleanStatus, DeveloperArtifactKind, DeveloperArtifactStatus, RemovalItemResult,
    RemovalPlanPreview, RemovalResult, ReviewedFileIdentity,
};
use crate::safety::{Blacklist, SymlinkGuard};
use neati_platform::description::PlatformEnvironment;
use neati_platform::{unix_timestamp, RemovalError};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use uuid::Uuid;

mod executor;
mod planner;
#[cfg(test)]
mod tests;
mod validate;

pub use executor::RemovalExecutor;
pub use planner::RemovalPlanner;
use validate::*;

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

impl RemovalTarget {
    fn is_gone(&self) -> bool {
        match &self.scope {
            RemovalScope::DeveloperArtifact { project_root, .. } => {
                went_away(&self.path, project_root)
            }
            RemovalScope::LargeFile { approved_parent } => went_away(&self.path, approved_parent),
            // What goes with an app depends on how its own removal ended.
            RemovalScope::AppBundle | RemovalScope::AppRelated => false,
        }
    }
}

/// Whether `path` went away while the folder `around` it is still there. With
/// that one missing too, its disk may only be disconnected.
fn went_away(path: &Path, around: &Path) -> bool {
    around.is_dir()
        && std::fs::symlink_metadata(path)
            .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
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
        workspace_identity: Box<ReviewedFileIdentity>,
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
        /// What a build output held when it was approved that no build wrote.
        by_hand: crate::developer_artifacts::by_hand::ByHand,
    },
}

#[derive(Debug, Clone)]
pub struct RemovalPlan {
    pub id: Uuid,
    pub created_at: u64,
    pub inventory_id: String,
    pub targets: Vec<RemovalTarget>,
    /// The cleanup rules that chose the targets, when no person reviewed them
    /// one by one. They are asked again right before each removal.
    pub chosen_by: Option<crate::models::CleanupRules>,
    /// Chosen items that changed since the scan or are gone, each with what
    /// that means for it. The result names them like any other item.
    pub left_out: Vec<RemovalItemResult>,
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
    /// The whole project folders this plan removes, by item.
    pub fn project_folders(&self) -> std::collections::HashMap<String, PathBuf> {
        self.targets
            .iter()
            .filter(|target| {
                matches!(
                    &target.scope,
                    // A trim keeps its folder (#537).
                    RemovalScope::DeveloperArtifact { stale_units, .. } if stale_units.is_empty()
                )
            })
            .map(|target| (target.item_id.clone(), target.path.clone()))
            .collect()
    }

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
            left_out: self.left_out.clone(),
        }
    }
}
