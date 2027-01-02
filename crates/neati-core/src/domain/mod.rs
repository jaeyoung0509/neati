//! Product semantics that would still make sense if neati had a CLI instead
//! of a desktop application.
//!
//! Nothing in this module knows about Tauri, a webview, a window, or a native
//! OS binding. It is checked by `scripts/check_core_boundaries.cjs`, which
//! fails the build when a dependency that would end that property appears in
//! `neati-core`'s resolved graph.
//!
//! The module is organized by what a concept *is*, not by which screen shows
//! it:
//!
//! - [`scan`] — what was measured, and whether it may be cleaned
//! - [`cleanup`] — what may be deleted, and the authorization that says so
//! - [`storage`] — the vocabulary and thresholds of the storage workflows
//! - [`share`] — what a link to files on this Mac may hand out, and how long
//! - [`startup`] — what starts by itself, and what a person may do about it
//! - [`agent_waits`] — which agents wait for the person
//! - [`disk_map`] — what fills the disk, folder by folder
//! - [`heat`] — whether the machine is too hot, in the system's own words
//! - [`app_names`] — what a person calls the app a folder belongs to
//! - [`app_updates`] — which installed apps have a newer version
//! - [`platform`] — what this platform can do, and what it calls things
//! - [`risk`] — how much consequence a cleanup carries
//! - [`identity`] — whether a path still names the file that was measured
//! - [`paths`] — path values whose invariants are enforced at construction
//! - [`observation`] — how far a reading may be trusted, and how long
//! - [`lease`] — how long, and how often, something shown may be acted on

pub mod agent_waits;
pub mod app_names;
pub mod app_updates;
pub mod category;
pub mod cleanup;
pub mod disk_map;
pub mod error;
pub mod heat;
pub mod identity;
pub mod lease;
pub mod observation;
pub mod paths;
pub mod platform;
pub mod risk;
pub mod scan;
pub mod share;
pub mod startup;
pub mod storage;

pub use category::Category;
pub use cleanup::{
    CleanStrategy, CleanupMode, DeletePlan, DeleteTarget, EntryKind, StructuredStateKind,
};
pub use error::{NeatiError, NeatiResult};
pub use heat::HeatLevel;
pub use identity::{CleanupIdentity, FileIdentity, ModifiedStamp, ReviewedFileIdentity};
pub use lease::LeaseStore;
pub use observation::{is_within_window, ObservationQuality};
pub use paths::{AbsolutePath, CanonicalPath, PathViolation};
pub use platform::{
    CapabilityAccess, PlatformAccelerator, PlatformCapabilities, PlatformCapabilityError,
    PlatformContext, PlatformFeature, PlatformFeatureCapability, PlatformFeatureStatus,
    PlatformKind,
};
pub use risk::{RiskSummary, RiskTier};
pub use scan::{
    derive_cleanup_disposition, is_safety_blocked_reason, AgeObservation, CacheArtifactKind,
    CacheManagementMode, CacheMetadata, CacheSizeSemantics, CacheUsageConfidence, CategoryResult,
    CleanupDisposition, CleanupEligibility, CleanupOwnership, CleanupUnit, CleanupUnitKind,
    DispositionFacts, EligibilityBucket, EligibilityGate, EligibilitySummary, FileSize,
    OwnershipConfidence, ScanItem, ScanMetrics, ScanResult,
};
pub use storage::{
    AppInstallSource, AppRelatedConfidence, AppRelatedKind, LargeFileFilter, LargeFileKind,
};
