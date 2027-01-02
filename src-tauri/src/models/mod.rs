//! The desktop crate's model surface.
//!
//! Product semantics live in `neati_core`. This module re-exports them
//! alongside the DTOs that only the desktop adapter produces, so a command or
//! service module keeps one import root (`crate::models::…`) and does not have
//! to know which side of the boundary a given concept landed on.
//!
//! What is here rather than in `neati_core` is what does not survive the
//! question "would this still make sense if neati had a CLI instead of a
//! Tauri window?" — AI provider snapshots, Docker and metrics readings,
//! keep-awake rules, developer-port state, agent activity, developer
//! artifacts, diagnostics, and the persisted user settings document.
//!
//! The re-exports are listed by name, not globbed: a glob would silently
//! absorb a future core type into this namespace, and the compiler cannot warn
//! about a name that was never written down.

mod cleanup_quit;
pub use cleanup_quit::*;
pub mod agent_activity;
pub mod agent_leftovers;
pub mod agent_sessions;
pub mod ai_control_center;
pub mod ai_profiles;
pub mod ai_usage;
pub mod automatic_clean;
pub mod awake;
pub mod cleanup_rules;
pub mod command_line;
pub mod dev_ports;
pub mod developer_artifacts;
pub mod diagnostics;
pub mod disk_alerts;
pub mod disk_growth;
pub mod docker;
pub mod history;
pub mod lid_work;
pub mod local_model;
pub mod login;
pub mod metrics;
pub mod one_button;
pub mod settings;
pub mod signature;
pub mod task_finish;
pub mod update;
pub mod worktrees;

pub use agent_activity::*;
pub use agent_leftovers::*;
pub use agent_sessions::*;
pub use ai_control_center::*;
pub use ai_profiles::*;
pub use ai_usage::*;
pub use automatic_clean::*;
pub use awake::*;
pub use cleanup_rules::*;
pub use command_line::*;
pub use dev_ports::*;
pub use developer_artifacts::*;
pub use diagnostics::*;
pub use disk_alerts::*;
pub use disk_growth::*;
pub use docker::*;
pub use history::*;
pub use lid_work::*;
pub use local_model::*;
pub use login::*;
pub use metrics::*;
pub use neati_platform::PlatformCapabilitiesProvider;
pub use one_button::*;
pub use settings::*;
pub use signature::*;
pub use task_finish::*;
pub use update::*;
pub use worktrees::*;

// ---------------------------------------------------------------------------
// neati domain semantics, re-exported from `neati_core`.
// ---------------------------------------------------------------------------

pub use neati_core::application::dto::agent_waits::AgentWait;
pub use neati_core::application::dto::app_updates::{AppUpdate, AppUpdateReport};
pub use neati_core::application::dto::cleanup::{
    CleanEvent, CleanFailureReason, CleanItemResult, CleanResult, CleanStatus, CleanupFailure,
    CleanupFailureScope, CleanupProgressSink, PlanPreview, PlanRefusalPreview, PlanTargetPreview,
};
pub use neati_core::application::dto::developer_tools::{
    ClaudeVersion, ClaudeVersionUse, RustToolchain, ToolReport, ToolUpdate, ToolchainUse,
    UnneededTool, UnneededTools,
};
pub use neati_core::application::dto::disk_map::{
    DiskMapFolder, DiskMapItem, DiskMapProgress, DiskMapStep,
};
pub use neati_core::application::dto::file_share::{
    ActiveInbox, ActiveShare, EndedInbox, FileInboxStatus, FileShareStatus, InboxFile,
    InboxSelection, ShareConfirmation, ShareFile, ShareFileWarning, ShareRefusedFile,
    ShareSelection, SharedFileProgress,
};
pub use neati_core::application::dto::identical_files::{
    IdenticalCopy, IdenticalGroup, IdenticalReport, IdenticalSearchProgress, KeptCopy, KeptReason,
    SharedOutcome,
};
pub use neati_core::application::dto::scan::{
    CancellationProbe, NeverCancelled, PublishedScan, ResumeScanRequest, ScanDiscovery, ScanEvent,
    ScanProgressSink, ScanRequest,
};
pub use neati_core::application::dto::startup::{StartupInventory, StartupItem};
pub use neati_core::application::dto::storage::{
    AppLeftoverInventory, AppLeftoverItem, AppRelatedItem, AppUninstallInspection, InstalledApp,
    InstalledAppInventory, LargeFileItem, LargeFileScanEvent, LargeFileScanRequest,
    LargeFileScanResult, RemovalItemResult, RemovalPlanPreview, RemovalResult,
};
pub use neati_core::application::dto::temporary_storage::{
    TemporaryRemovalOption, TemporaryReviewPreview, TemporaryStorageEvent,
    TemporaryStorageInventory, TemporaryStorageItem, TemporaryUsageObservation,
};
pub use neati_core::domain::app_updates::{UpdateDoubt, UpdateSource, UpdateStatus, UpdateStep};
pub use neati_core::domain::category::Category;
pub use neati_core::domain::cleanup::{
    classify_structured_state, CleanStrategy, CleanerFamily, CleanupMode, CleanupOperation,
    ContainerCleanup, DeletePlan, DeleteTarget, EntryKind, FilesystemCleanup, FilesystemMutation,
    OwnerProviderAuthorization, OwnerProviderExecution, OwnerProviderRefusal,
    OwnerProviderSelection, OwnerProviderUnit, OwnerStoreObservation, OwnerUnitMeasurement,
    OwnerUnitMeasurer, OwnerUnitObservation, OwnerUnitOutcome, OwnerUnitRefusal, OwnerUnitState,
    PathFacts, PlanItemRefusal, ProviderCleanup, ProviderStatus, RunningProcessPolicy,
    RunningProcessProbe, StructuredStateKind, StructuredStatePolicy,
};
pub use neati_core::domain::error::{NeatiError, NeatiResult};
pub use neati_core::domain::identity::{
    CleanupIdentity, FileIdentity, ModifiedStamp, ReviewedFileIdentity,
};
pub use neati_core::domain::observation::ObservationQuality;
pub use neati_core::domain::paths::{AbsolutePath, CanonicalPath, PathViolation};
pub use neati_core::domain::platform::{
    CapabilityAccess, PlatformAccelerator, PlatformCapabilities, PlatformCapabilityError,
    PlatformContext, PlatformFeature, PlatformFeatureCapability, PlatformFeatureStatus,
    PlatformKind,
};
pub use neati_core::domain::risk::{RiskSummary, RiskTier};
pub use neati_core::domain::scan::{
    derive_cleanup_disposition, is_safety_blocked_reason, resolve_unit_overlaps,
    resolve_unit_overlaps_indexed, resolve_unit_overlaps_with, AgeObservation, CacheArtifactKind,
    CacheManagementMode, CacheMetadata, CacheSizeSemantics, CacheUsageConfidence, CategoryResult,
    CleanupDisposition, CleanupEligibility, CleanupOverlap, CleanupOwnership, CleanupUnit,
    CleanupUnitIdentity, CleanupUnitKind, DispositionFacts, EligibilityBucket, EligibilityGate,
    EligibilitySummary, FileSize, OverlappedDiscovery, OwnershipConfidence, PathIdentity,
    ProviderRestriction, RetentionReason, ScanGap, ScanGapKind, ScanItem, ScanResult,
    StaleEntryObservation, UnitRelationship,
};
pub use neati_core::domain::share::{ShareEnd, ShareReach, ShareTerms};
pub use neati_core::domain::startup::{
    StartupControl, StartupProgram, StartupScope, StartupState, StartupTrigger,
};
pub use neati_core::domain::storage::{
    AppInstallSource, AppLeftoverClassification, AppRelatedConfidence, AppRelatedKind,
    ArtifactOwnershipEvidence, ArtifactOwnershipUncertainty, LargeFileFilter, LargeFileKind,
};
pub use neati_core::domain::storage::{
    TemporaryContentKind, TemporaryRemovalMode, TemporaryReviewConsent, TemporaryUsageState,
};
