//! Bounded no-follow observations of exact temporary units. These snapshots
//! are evidence, not permission: only the dedicated reviewed service may use
//! `remove_reviewed_unit` after binding explicit consent to its private plan.
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
#[cfg(unix)]
use std::sync::atomic::Ordering;
#[cfg(unix)]
use std::time::{Duration, Instant};

use crate::{unix_timestamp, PlatformEnvironment};
use neati_core::application::dto::temporary_storage::TemporaryUsageObservation;
use neati_core::domain::identity::FileIdentity;
use neati_core::domain::platform::PlatformKind;
use neati_core::domain::storage::{TemporaryContentKind, TemporaryUsageState};

/// Units one review lists and one plan may hold.
pub const MAX_TEMPORARY_UNITS: usize = 512;
/// Entries of the temporary roots one scan looks at. A development Mac had
/// 3,173, nearly all of them tiny (#599).
#[cfg(unix)]
const MAX_ROOT_ENTRIES: usize = 16_384;
#[cfg(unix)]
const MAX_UNIT_ENTRIES: usize = 250_000;
#[cfg(unix)]
const MAX_UNIT_DEPTH: usize = 96;
#[cfg(unix)]
const UNIT_TIME: Duration = Duration::from_secs(20);

#[derive(Debug, Clone)]
pub struct TemporaryUnitSnapshot {
    framework: Option<neati_core::domain::storage::FrameworkGeneratedKind>,
    pub root: PathBuf,
    pub root_identity: FileIdentity,
    pub path: PathBuf,
    pub identity: FileIdentity,
    pub ancestors: Vec<FileIdentity>,
    pub fingerprint: String,
    pub changed_at: Option<(i64, i64)>,
    pub physical_overlap: bool,
    pub logical_bytes: Option<u64>,
    pub allocated_bytes: Option<u64>,
    pub newest_activity: Option<u64>,
    pub partial: bool,
    pub blocked_reason: Option<String>,
    pub contents: Vec<TemporaryContentKind>,
}

mod usage;
use usage::observe_with_inspection_handles;
pub use usage::{observe_temporary_use, observe_temporary_use_batch, unknown_usage};
#[cfg(test)]
mod tests;
#[cfg(unix)]
mod unix;

/// What a candidate is, which decides whether it can ever be removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemporaryCandidateKind {
    /// A direct child of a temporary root.
    Direct,
    /// The scratch folder of one coding-agent session (#599).
    AgentSession,
    /// Files every session of that agent shares. Observed, never offered.
    AgentShared,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemporaryCandidate {
    pub root: PathBuf,
    pub path: PathBuf,
    pub kind: TemporaryCandidateKind,
}

#[derive(Debug, Default)]
pub struct TemporaryCandidates {
    pub units: Vec<TemporaryCandidate>,
    /// Sockets, pipes and links directly in a root. They hold no bytes.
    pub without_bytes: usize,
    pub notes: Vec<String>,
    pub partial: bool,
}

/// Direct children, except that an agent's shared scratch folder is listed one
/// session at a time. Aliased roots are deduplicated by stable identity; nested
/// stated roots are omitted from the root list to avoid double counting.
pub fn enumerate_temporary_units(environment: &PlatformEnvironment) -> TemporaryCandidates {
    #[cfg(unix)]
    {
        unix::enumerate(environment)
    }
    #[cfg(not(unix))]
    {
        let _ = environment;
        TemporaryCandidates {
            notes: vec!["Temporary review is unavailable on this host.".into()],
            ..TemporaryCandidates::default()
        }
    }
}

pub fn snapshot_temporary_unit(
    environment: &PlatformEnvironment,
    root: &Path,
    path: &Path,
    cancel: &AtomicBool,
) -> TemporaryUnitSnapshot {
    #[cfg(unix)]
    {
        unix::snapshot(environment, root, path, cancel, None)
    }
    #[cfg(not(unix))]
    {
        let _ = (environment, cancel);
        TemporaryUnitSnapshot {
            framework: None,
            root: root.into(),
            path: path.into(),
            root_identity: FileIdentity::UNKNOWN,
            identity: FileIdentity::UNKNOWN,
            fingerprint: String::new(),
            changed_at: None,
            physical_overlap: false,
            logical_bytes: None,
            ancestors: vec![],
            allocated_bytes: None,
            newest_activity: None,
            partial: true,
            blocked_reason: Some(
                "This platform has no implemented current-user/no-follow temporary adapter.".into(),
            ),
            contents: vec![TemporaryContentKind::Unknown],
        }
    }
}

pub fn recheck_temporary_unit(
    environment: &PlatformEnvironment,
    reviewed: &TemporaryUnitSnapshot,
    cancel: &AtomicBool,
) -> Result<TemporaryUnitSnapshot, String> {
    if reviewed.blocked_reason.is_some() {
        return Err(reviewed.blocked_reason.clone().unwrap_or_default());
    }
    let current = if let Some(kind) = reviewed.framework {
        snapshot_framework_unit(environment, &reviewed.root, &reviewed.path, kind, cancel)?
    } else {
        snapshot_temporary_unit(environment, &reviewed.root, &reviewed.path, cancel)
    };
    if let Some(reason) = &current.blocked_reason {
        return Err(reason.clone());
    }
    if !current.root_identity.same_entity(reviewed.root_identity)
        || !current.identity.same_entity(reviewed.identity)
        || current.ancestors != reviewed.ancestors
        || current.changed_at != reviewed.changed_at
        || current.fingerprint != reviewed.fingerprint
    {
        return Err("This changed since the scan, so it was kept. Scan again.".into());
    }
    Ok(current)
}

/// The caller owns consent. Native mutation first binds the reviewed identity
/// through held descriptors and atomically stages the exact unit. A substituted
/// name is restored rather than permanently removed; a failed permanent removal is restored
/// when the original name remains free. Source paths are never shell arguments.
pub fn remove_reviewed_unit(
    environment: &PlatformEnvironment,
    reviewed: &TemporaryUnitSnapshot,
    accept_unknown_usage: bool,
    final_owner_scope: Option<&Path>,
    backend: &dyn crate::removal::RemovalBackend,
) -> Result<(), crate::RemovalError> {
    #[cfg(target_os = "macos")]
    {
        unix::remove_permanently(
            environment,
            reviewed,
            accept_unknown_usage,
            final_owner_scope,
            backend,
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (
            environment,
            reviewed,
            accept_unknown_usage,
            final_owner_scope,
            backend,
        );
        Err(crate::RemovalError::Failed(
            "Temporary-folder removal is unavailable on this platform.".into(),
        ))
    }
}

/// Inspect an exact typed generated child or a recorded generated-only whole
/// default. The result is format evidence; the planner still owns metadata,
/// scope, ownership and use authorization. Project configuration is never run.
pub fn verify_framework_generated_tree(
    environment: &PlatformEnvironment,
    path: &Path,
    kind: neati_core::domain::storage::FrameworkGeneratedKind,
    cancel: &AtomicBool,
) -> Result<String, String> {
    if environment.platform() != PlatformKind::Macos {
        return Err("Generated framework cleanup has a macOS use/ownership adapter only.".into());
    }
    #[cfg(unix)]
    {
        unix::verify_framework(environment, path, kind, cancel)
    }
    #[cfg(not(unix))]
    {
        let _ = (path, kind, cancel);
        Err("This host has no implemented generated-framework filesystem adapter.".into())
    }
}

/// Exact typed framework scope, independently of temporary-root facts. The
/// domain planner still owns manifest/config/Git and explicit review consent.
pub fn snapshot_framework_unit(
    environment: &PlatformEnvironment,
    project: &Path,
    path: &Path,
    kind: neati_core::domain::storage::FrameworkGeneratedKind,
    cancel: &AtomicBool,
) -> Result<TemporaryUnitSnapshot, String> {
    if environment.platform() != PlatformKind::Macos || path != project.join(kind.relative()) {
        return Err("Framework removal requires the exact reviewed macOS default scope.".into());
    }
    #[cfg(unix)]
    {
        Ok(unix::snapshot(
            environment,
            project,
            path,
            cancel,
            Some(kind),
        ))
    }
    #[cfg(not(unix))]
    {
        let _ = cancel;
        Err("No framework filesystem adapter on this host.".into())
    }
}

/// The use probe that runs immediately before a reviewed unit is removed.
pub type FinalUseProbe =
    dyn Fn(&PlatformEnvironment, &Path, &[i32]) -> TemporaryUsageObservation + Send + Sync;

/// The native final use probe: a bounded `lsof` over the unit that ignores
/// only the caller's exact inspection handles.
pub fn native_final_use_probe(
    environment: &PlatformEnvironment,
    path: &Path,
    inspection_fds: &[i32],
) -> TemporaryUsageObservation {
    observe_with_inspection_handles(environment, path, inspection_fds)
}

/// Permanently removes one reviewed framework unit after the final provenance,
/// metadata and use checks. Production passes [`native_final_use_probe`].
pub fn remove_reviewed_framework_unit_with_probe(
    environment: &PlatformEnvironment,
    reviewed: &TemporaryUnitSnapshot,
    backend: &dyn crate::removal::RemovalBackend,
    final_probe: &dyn Fn(&PlatformEnvironment, &Path, &[i32]) -> TemporaryUsageObservation,
    final_provenance: &dyn Fn(&Path) -> Result<(), String>,
    final_metadata: &dyn Fn() -> Result<(), String>,
) -> Result<(), crate::RemovalError> {
    if reviewed.framework.is_none() {
        return Err(crate::RemovalError::Failed(
            "A typed framework snapshot is required.".into(),
        ));
    }
    #[cfg(target_os = "macos")]
    {
        unix::remove_permanently_with_final_check(
            environment,
            reviewed,
            false,
            Some(&reviewed.root),
            backend,
            final_probe,
            Some((final_provenance, final_metadata)),
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (
            environment,
            backend,
            final_probe,
            final_provenance,
            final_metadata,
        );
        Err(crate::RemovalError::Failed(
            "Framework removal is unavailable on this host.".into(),
        ))
    }
}
