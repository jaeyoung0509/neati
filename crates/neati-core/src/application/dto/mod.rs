//! Serializable projections, grouped by the workflow that produces them.

pub mod agent_waits;
pub mod app_updates;
pub mod cleanup;
pub mod developer_tools;
pub mod disk_map;
pub mod file_share;
pub mod identical_files;
pub mod scan;
pub mod startup;
pub mod storage;
pub mod temporary_storage;

pub use cleanup::{
    CleanEvent, CleanFailureReason, CleanItemResult, CleanResult, CleanStatus, PlanPreview,
    PlanTargetPreview,
};
pub use scan::{PublishedScan, ResumeScanRequest, ScanDiscovery, ScanEvent};
pub use storage::{
    AppRelatedItem, AppUninstallInspection, InstalledApp, InstalledAppInventory, LargeFileItem,
    LargeFileScanEvent, LargeFileScanRequest, LargeFileScanResult, RemovalItemResult,
    RemovalPlanPreview, RemovalResult,
};

pub mod empty_trash;
