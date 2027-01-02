mod bundle;
pub mod leftovers;
mod measure;
mod running;
mod scan;

#[cfg(not(target_os = "windows"))]
use bundle::*;
use measure::*;
pub(crate) use running::executable_owns_namespace;
pub use running::RunningApplications;
#[cfg(not(target_os = "windows"))]
pub(crate) use scan::is_neati_identity;
pub use scan::ApplicationScanner;

use crate::large_files::identity_from_path;
#[cfg(not(target_os = "windows"))]
use crate::models::AppInstallSource;
use crate::models::{
    AppRelatedConfidence, AppRelatedItem, AppRelatedKind, AppUninstallInspection, InstalledApp,
    ObservationQuality, ReviewedFileIdentity,
};
use crate::safety::Blacklist;
use neati_platform::description::PlatformEnvironment;
use neati_platform::unix_timestamp;
#[cfg(not(target_os = "windows"))]
use plist::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;

const MAX_INCOMPLETE_REASONS: usize = 32;

#[derive(Debug, Clone)]
pub struct AppRecord {
    pub app: InstalledApp,
    pub path: PathBuf,
    pub identity: ReviewedFileIdentity,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPathMeasurement {
    pub logical_size: u64,
    pub allocated_size: u64,
    pub complete: bool,
    pub incomplete_reason: Option<String>,
    pub skipped_entries: u64,
}

impl AppPathMeasurement {
    pub fn quality(&self) -> ObservationQuality {
        if self.complete && self.skipped_entries == 0 {
            ObservationQuality::Fresh
        } else if self.logical_size > 0 || self.allocated_size > 0 {
            ObservationQuality::Partial
        } else {
            ObservationQuality::Unavailable
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppInventory {
    pub inventory_id: String,
    pub records: HashMap<String, AppRecord>,
    pub created_at: u64,
    pub quality: ObservationQuality,
    pub skipped_entry_count: u64,
    pub incomplete_reasons: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct RelatedRecord {
    pub item: AppRelatedItem,
    pub path: PathBuf,
    pub identity: ReviewedFileIdentity,
}

#[derive(Debug, Clone)]
pub struct AppInspectionRecord {
    pub inspection: AppUninstallInspection,
    pub app_path: PathBuf,
    pub app_identity: ReviewedFileIdentity,
    pub related: HashMap<String, RelatedRecord>,
    pub created_at: u64,
}

/// Filesystem probe seam for application discovery and size inspection.
/// Allows deterministic testing of permission and I/O failures without altering host permissions.
pub trait AppFsProbe: Send + Sync {
    fn symlink_metadata(&self, path: &Path) -> std::io::Result<fs::Metadata> {
        fs::symlink_metadata(path)
    }

    fn read_dir(&self, path: &Path) -> std::io::Result<fs::ReadDir> {
        fs::read_dir(path)
    }
}

pub struct NativeAppFsProbe;

impl AppFsProbe for NativeAppFsProbe {}

#[cfg(test)]
mod tests;
