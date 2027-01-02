//! What the storage workflows report across the interface boundary.
//!
//! Every structure here is an observation: an inventory, a scan result, a
//! preview, or a progress step. The taxonomy those observations are described
//! with — what kind of large file this is, what a filter means, how strong a
//! relationship is — lives in [`crate::domain::storage`]. The authority that
//! turns a selection into a mutation never appears here: a `RemovalPlanPreview`
//! carries a plan ID and byte totals, not the plan.

use super::cleanup::CleanStatus;
use crate::domain::storage::{
    AppInstallSource, AppLeftoverClassification, AppRelatedConfidence, AppRelatedKind,
    LargeFileFilter, LargeFileKind,
};
use crate::domain::ObservationQuality;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct LargeFileItem {
    pub id: String,
    pub name: String,
    pub display_parent: String,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub logical_size: u64,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub allocated_size: u64,
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub modified_at: Option<u64>,
    pub kind: LargeFileKind,
    pub extension: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct LargeFileScanRequest {
    pub roots: Vec<String>,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub min_size_bytes: u64,
    #[serde(default)]
    pub filter: LargeFileFilter,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct LargeFileScanResult {
    pub scan_id: String,
    pub items: Vec<LargeFileItem>,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub entries_scanned: u64,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub skipped_entries: u64,
    pub cancelled: bool,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LargeFileScanEvent {
    Started {
        scan_id: String,
    },
    RootStarted {
        root: String,
    },
    Progress {
        root: String,
        #[serde(with = "crate::ipc_numeric::u64")]
        #[specta(type = u64)]
        entries_scanned: u64,
        #[serde(with = "crate::ipc_numeric::u64")]
        #[specta(type = u64)]
        matches_found: u64,
    },
    ItemFound {
        item: LargeFileItem,
    },
    RootFinished {
        root: String,
    },
    Finished {
        result: LargeFileScanResult,
    },
    Cancelled {
        scan_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct InstalledApp {
    pub id: String,
    pub name: String,
    pub bundle_id: Option<String>,
    pub version: Option<String>,
    pub display_path: String,
    pub executable_name: Option<String>,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub logical_size: u64,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub allocated_size: u64,
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub modified_at: Option<u64>,
    /// When the person last opened it, as the system recorded it.
    #[serde(default, with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub last_opened_at: Option<u64>,
    pub install_source: AppInstallSource,
    pub is_running: bool,
    pub is_system_protected: bool,
    #[serde(default)]
    pub quality: ObservationQuality,
    #[serde(default)]
    pub size_quality: ObservationQuality,
    #[serde(default)]
    pub incomplete_reason: Option<String>,
    #[serde(default, with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub skipped_entries: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct InstalledAppInventory {
    pub apps: Vec<InstalledApp>,
    pub quality: ObservationQuality,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub skipped_entry_count: u64,
    pub incomplete_reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AppLeftoverItem {
    pub id: String,
    pub name: String,
    pub display_path: String,
    pub kind: AppRelatedKind,
    pub classification: AppLeftoverClassification,
    pub owner_names: Vec<String>,
    pub evidence: String,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub logical_size: u64,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub allocated_size: u64,
    pub quality: ObservationQuality,
    pub incomplete_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AppLeftoverInventory {
    pub items: Vec<AppLeftoverItem>,
    pub quality: ObservationQuality,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub observed_roots: u64,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub skipped_entry_count: u64,
    pub incomplete_reasons: Vec<String>,
    pub limitation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AppRelatedItem {
    pub id: String,
    pub name: String,
    pub display_path: String,
    pub kind: AppRelatedKind,
    pub confidence: AppRelatedConfidence,
    pub evidence: String,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub logical_size: u64,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub allocated_size: u64,
    pub selected_by_default: bool,
    #[serde(default)]
    pub quality: ObservationQuality,
    #[serde(default)]
    pub incomplete_reason: Option<String>,
    #[serde(default, with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub skipped_entries: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AppUninstallInspection {
    pub inspection_id: String,
    pub app: InstalledApp,
    pub related_items: Vec<AppRelatedItem>,
    pub incomplete: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct RemovalPlanPreview {
    pub id: uuid::Uuid,
    pub item_count: usize,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub logical_size: u64,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub allocated_size: u64,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub expires_at: u64,
    #[serde(default)]
    pub size_is_lower_bound: bool,
    /// Chosen items the plan leaves alone: they changed since the scan or are
    /// gone. The counts and sizes above do not include them, so a plan can be
    /// for nothing at all.
    #[serde(default)]
    pub left_out: Vec<RemovalItemResult>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct RemovalItemResult {
    pub item_id: String,
    pub status: CleanStatus,
    pub message: String,
    /// It went away before its turn came. Nothing was kept and nothing failed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub already_gone: bool,
}

impl RemovalItemResult {
    /// An item that was gone before neati got to it.
    pub fn gone(item_id: String) -> Self {
        Self {
            item_id,
            status: CleanStatus::Skipped,
            message: "It was already gone.".into(),
            already_gone: true,
        }
    }
}

/// What a reviewed removal did. Every item counts once, by its own status,
/// and one that was already gone does not count.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
pub struct RemovalResult {
    pub removed_count: usize,
    /// Some of it is gone, and the rest is still there.
    pub partial_count: usize,
    /// It should have gone and could not.
    pub failed_count: usize,
    /// It was left alone: in use, changed, or no longer what was approved.
    pub skipped_count: usize,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub removed_allocated_size: u64,
    pub items: Vec<RemovalItemResult>,
    #[serde(default)]
    pub size_is_lower_bound: bool,
}

impl RemovalResult {
    /// Adds an item that was still there when its turn came.
    pub fn record(&mut self, item_id: String, status: CleanStatus, message: impl Into<String>) {
        self.add(RemovalItemResult {
            item_id,
            status,
            message: message.into(),
            already_gone: false,
        });
    }

    /// Adds one item. The counts come only from here, so they cannot disagree
    /// with the items.
    pub fn add(&mut self, item: RemovalItemResult) {
        if !item.already_gone {
            let count = match item.status {
                CleanStatus::Success => &mut self.removed_count,
                CleanStatus::Partial => &mut self.partial_count,
                CleanStatus::Failed => &mut self.failed_count,
                CleanStatus::Skipped => &mut self.skipped_count,
            };
            *count += 1;
        }
        self.items.push(item);
    }
}

#[cfg(test)]
mod leftover_numeric_tests {
    use super::*;
    #[test]
    fn leftover_real_models_preserve_safe_numbers_and_refuse_unsafe_bytes_and_counts() {
        let mut item = AppLeftoverItem {
            id: "read-only".into(),
            name: "fixture".into(),
            display_path: "/fixture".into(),
            kind: AppRelatedKind::Cache,
            classification: AppLeftoverClassification::PossibleRemovedOwner,
            owner_names: vec![],
            evidence: "limited observation".into(),
            logical_size: crate::ipc_numeric::MAX_SAFE_INTEGER,
            allocated_size: 4096,
            quality: ObservationQuality::Fresh,
            incomplete_reason: None,
        };
        let json = serde_json::to_string(&item).unwrap();
        assert_eq!(
            serde_json::from_str::<AppLeftoverItem>(&json).unwrap(),
            item
        );
        item.logical_size += 1;
        assert!(serde_json::to_string(&item).is_err());
        item.logical_size = 1;
        item.allocated_size = crate::ipc_numeric::MAX_SAFE_INTEGER + 1;
        assert!(serde_json::to_string(&item).is_err());
        let mut inventory = AppLeftoverInventory {
            items: vec![],
            quality: ObservationQuality::Fresh,
            observed_roots: crate::ipc_numeric::MAX_SAFE_INTEGER + 1,
            skipped_entry_count: 0,
            incomplete_reasons: vec![],
            limitation: "read-only".into(),
        };
        assert!(serde_json::to_string(&inventory).is_err());
        inventory.observed_roots = 6;
        inventory.skipped_entry_count = crate::ipc_numeric::MAX_SAFE_INTEGER + 1;
        assert!(serde_json::to_string(&inventory).is_err());
    }
}
