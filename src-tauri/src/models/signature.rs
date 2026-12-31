use crate::models::{
    CacheArtifactKind, CacheManagementMode, CacheMetadata, CacheSizeSemantics,
    CacheUsageConfidence, Category, CleanStrategy, CleanerFamily, CleanupOwnership,
    CleanupUnitKind, EligibilityGate, NeatiError, PlatformKind, RiskTier, RunningProcessPolicy,
    StructuredStatePolicy,
};
use serde::{Deserialize, Serialize};

mod validation;

/// Whether a signature's scope has to be enabled before it is discovered.
///
/// Discovery and deletion permission are decided separately. A signature whose
/// discovery is [`Self::ModeGated`] is only looked at when its scope is on; a
/// signature that opts into [`Self::Always`] is always inventoried, and the
/// scope decides whether the units it finds are eligible. Both states are
/// declared by the catalog, so a wider inventory is a deliberate statement
/// about a signature rather than a side effect of a settings toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum DiscoveryScope {
    /// Discovered only while the signature's scope is enabled.
    #[default]
    ModeGated,
    /// Always discovered; the scope decides only eligibility.
    Always,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct Signature {
    /// Explicit filesystem mutation channel; omitted catalogs keep legacy behavior.
    #[serde(default)]
    pub deletion_disposition: Option<neati_core::domain::cleanup::DeletionDisposition>,
    pub id: String,
    pub name: String,
    pub category: Category,
    /// The module that owns this entry's discovery and recovery contract.
    ///
    /// Category is presentation; family is backend ownership. Every embedded
    /// entry states both so adding a target cannot silently widen a generic
    /// scanner's responsibility.
    #[serde(default)]
    pub family: CleanerFamily,
    pub risk: RiskTier,
    pub strategy: CleanStrategy,
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub exclusions: Vec<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub min_age_days: Option<u32>,
    #[serde(default)]
    pub include_prefixes: Vec<String>,
    #[serde(default)]
    pub exclude_prefixes: Vec<String>,
    #[serde(default)]
    pub intensive_only: bool,
    #[serde(default)]
    pub platforms: Vec<PlatformKind>,
    #[serde(default)]
    pub provider: String,
    /// The lifecycle provider that performs this signature's action.
    ///
    /// Declared only by a signature whose strategy is
    /// [`CleanStrategy::LifecycleProvider`]: the provider is the operation, and
    /// the catalog names it so a manifest cannot reach a code path the catalog
    /// never named. Empty for every other strategy.
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub artifact_kind: CacheArtifactKind,
    #[serde(default)]
    pub consequence: String,
    /// Whether this signature is discovered outside its own scope.
    #[serde(default)]
    pub discovery: DiscoveryScope,
    /// What the signature's deletable object is, when the strategy and the age
    /// policy do not already determine it. Declared only to state something the
    /// derivation cannot: a named cache subtree under an application directory.
    #[serde(default)]
    pub unit: Option<CleanupUnitKind>,
    /// Who the catalog expects to own the locations this signature names.
    ///
    /// Stated rather than guessed: when it is empty, ownership falls back to
    /// the declared provider, and the confidence records which of the two
    /// happened so a message never presents an inference as a fact.
    #[serde(default)]
    pub owner: String,
    /// Specificity: the larger value wins when two signatures claim the same
    /// unit, so the outcome does not depend on map iteration order.
    #[serde(default)]
    pub priority: i32,
    /// Executables whose running state makes cleaning this signature's unit
    /// unsafe (a compiler or runtime holding the cache open).
    #[serde(default)]
    pub fail_if_running: Vec<String>,
}

/// Build-output directories whose every entry the named tool regenerates.
///
/// Owner decision (November 22, 2026, #350): Xcode DerivedData is removable
/// while Xcode's build tools are not running. It always contains object files,
/// libraries, built bundles and index databases, which the default policy
/// refuses, so the scan offered bytes the planner then left. Add an id here
/// only with the same evidence: the tool documents the directory as
/// disposable, and the signature names the processes that write it.
///
/// Owner decision (November 22, 2026, #350): Xcode iOS DeviceSupport symbol
/// sets are removable under their existing rule (inactive for 30 days, Xcode
/// and Simulator closed). They consist of `.dylib` symbol files that Xcode
/// downloads again when the device reconnects.
///
/// #480 adds the watchOS, tvOS, visionOS and macOS DeviceSupport folders on
/// the same evidence: Xcode writes the same per-OS-version symbol-set layout
/// beside the iOS folder, downloads it again when that device connects, and
/// the entries carry the same rule, unit, strategy and process guard. Each is
/// also listed in [`RETAIN_NEWEST_VERSION`], so the newest set per platform
/// stays.
pub const OWNER_GUARDED_BUILD_OUTPUT: [&str; 6] = [
    "dev.xcode.derived_data",
    "system.xcode_device_support",
    "system.xcode_watchos_device_support",
    "system.xcode_tvos_device_support",
    "system.xcode_visionos_device_support",
    "system.xcode_macos_device_support",
];

/// Signatures whose newest enumerated unit per parent folder is kept (#480).
///
/// Xcode needs the symbol set for the OS version of the device in hand, which
/// is the newest one in its platform folder; DevCleaner keeps it for the same
/// reason. The rule is granted by id so the scan, the planner and the
/// execution guard (which knows only a target's signature id) read one list,
/// and a plan cannot be built that omits it.
pub const RETAIN_NEWEST_VERSION: [&str; 5] = [
    "system.xcode_device_support",
    "system.xcode_watchos_device_support",
    "system.xcode_tvos_device_support",
    "system.xcode_visionos_device_support",
    "system.xcode_macos_device_support",
];

/// Whether a signature keeps the newest version among its enumerated units.
pub fn retains_newest_version(signature_id: &str) -> bool {
    RETAIN_NEWEST_VERSION.contains(&signature_id)
}

impl Signature {
    pub fn cache_metadata(&self) -> CacheMetadata {
        CacheMetadata {
            provider: if self.provider.is_empty() {
                "neati".to_string()
            } else {
                self.provider.clone()
            },
            management_mode: match self.strategy {
                CleanStrategy::Manual => CacheManagementMode::Advisory,
                CleanStrategy::ExternalCommand
                | CleanStrategy::LifecycleProvider
                | CleanStrategy::OwnerProvider
                | CleanStrategy::DockerPrune => CacheManagementMode::ToolManaged,
                CleanStrategy::DeleteContents
                | CleanStrategy::DeleteDirectory
                | CleanStrategy::DeleteStaleContents => CacheManagementMode::Neati,
            },
            artifact_kind: self.artifact_kind,
            consequence: self.consequence.clone(),
            size_semantics: match self.strategy {
                CleanStrategy::Manual => CacheSizeSemantics::Informational,
                CleanStrategy::ExternalCommand
                | CleanStrategy::LifecycleProvider
                | CleanStrategy::OwnerProvider
                | CleanStrategy::DockerPrune => CacheSizeSemantics::ConservativeLowerBound,
                CleanStrategy::DeleteContents
                | CleanStrategy::DeleteDirectory
                | CleanStrategy::DeleteStaleContents => CacheSizeSemantics::PhysicalReclaimable,
            },
            last_used_confidence: if self.min_age_days.is_some() {
                CacheUsageConfidence::Approximate
            } else {
                CacheUsageConfidence::Unknown
            },
        }
    }

    /// Who the catalog expects to own this signature's locations.
    pub fn ownership(&self) -> CleanupOwnership {
        if !self.owner.is_empty() {
            CleanupOwnership::declared(self.owner.clone())
        } else if !self.provider.is_empty() {
            CleanupOwnership::inferred(self.provider.clone())
        } else {
            CleanupOwnership::unknown()
        }
    }

    /// The cleanup-unit granularity of this signature.
    ///
    /// A declared granularity wins; otherwise it follows from what the
    /// signature's strategy and age policy already imply. Deriving rather than
    /// requiring keeps the catalog from restating a fact twice and then
    /// disagreeing with itself: a provider signature owns no path, a container
    /// prune owns no path, and an age policy that ages children means the child
    /// is the unit.
    pub fn unit_kind(&self) -> CleanupUnitKind {
        if let Some(declared) = self.unit {
            return declared;
        }
        match self.strategy {
            CleanStrategy::DockerPrune => CleanupUnitKind::ContainerResource,
            CleanStrategy::ExternalCommand
            | CleanStrategy::LifecycleProvider
            | CleanStrategy::OwnerProvider => CleanupUnitKind::ProviderAction,
            CleanStrategy::Manual => CleanupUnitKind::FixedPath,
            CleanStrategy::DeleteContents
            | CleanStrategy::DeleteDirectory
            | CleanStrategy::DeleteStaleContents => {
                if self.min_age_days.is_some() {
                    CleanupUnitKind::ChildNamespace
                } else {
                    CleanupUnitKind::FixedPath
                }
            }
        }
    }

    /// The unit granularity the strategy alone implies, used to reject a
    /// catalog that declares a granularity the strategy cannot honor.
    fn strategy_unit_kind(&self) -> CleanupUnitKind {
        match self.strategy {
            CleanStrategy::DockerPrune => CleanupUnitKind::ContainerResource,
            CleanStrategy::ExternalCommand
            | CleanStrategy::LifecycleProvider
            | CleanStrategy::OwnerProvider => CleanupUnitKind::ProviderAction,
            CleanStrategy::Manual => CleanupUnitKind::FixedPath,
            CleanStrategy::DeleteContents
            | CleanStrategy::DeleteDirectory
            | CleanStrategy::DeleteStaleContents => CleanupUnitKind::FixedPath,
        }
    }

    /// Whether this signature is discovered under the current scope.
    pub fn discovery_allows(&self, intensive_cleanup: bool) -> bool {
        match self.discovery {
            DiscoveryScope::Always => true,
            DiscoveryScope::ModeGated => intensive_cleanup || !self.intensive_only,
        }
    }

    /// The scan-policy gate that applies to every unit this signature finds.
    pub fn eligibility_gate(&self, intensive_cleanup: bool) -> EligibilityGate {
        if self.intensive_only && !intensive_cleanup {
            EligibilityGate::IntensiveCleanupDisabled
        } else {
            EligibilityGate::Open
        }
    }

    /// The process guard the execution boundary applies to this signature.
    pub fn process_guard(&self) -> RunningProcessPolicy {
        let guard = RunningProcessPolicy::guarding(self.fail_if_running.clone());
        if self.provider == "Gradle" {
            guard.with_gradle_owner()
        } else {
            guard
        }
    }

    /// Resolve an inferred macOS cache owner from the trusted target location.
    /// The same policy is used by discovery, planning and execution.
    pub fn process_guard_for(
        &self,
        path: &std::path::Path,
        environment: &neati_platform::PlatformEnvironment,
    ) -> RunningProcessPolicy {
        let mut guard = self.process_guard();
        if environment.platform() == PlatformKind::Macos
            && environment.user_home().is_some_and(|home| {
                path.starts_with(home.join("Library/Containers"))
                    || path.starts_with(home.join("Library/Group Containers"))
                    || path.starts_with(home.join("Library/Logs"))
            })
        {
            guard = guard.with_open_files(path.to_path_buf());
        }
        if !self.fail_if_running.is_empty()
            || guard.guards_gradle()
            || environment.platform() != PlatformKind::Macos
        {
            return guard;
        }
        let Some(home) = environment.user_home() else {
            return guard;
        };
        // Ordinary pruned payloads retain structured-state protection. A running
        // app alone does not make every cache/log file busy; use the exact unit.
        // Explicit executable guards above and coupled provider stores stay strict.
        if matches!(
            self.strategy,
            CleanStrategy::DeleteContents | CleanStrategy::DeleteStaleContents
        ) && self.risk != RiskTier::Manual
            && (path.starts_with(home.join("Library/Caches"))
                || path.starts_with(home.join("Library/Logs")))
        {
            return guard.with_open_files(path.to_path_buf());
        }
        for root in [
            "Library/Caches",
            "Library/Application Support",
            "Library/Containers",
            "Library/Group Containers",
            "Library/Logs",
        ] {
            if let Ok(relative) = path.strip_prefix(home.join(root)) {
                if let Some(owner) = relative
                    .components()
                    .next()
                    .and_then(|part| part.as_os_str().to_str())
                {
                    return guard.with_cache_owner(owner.to_string());
                }
            }
        }
        guard
    }

    /// The structured-state rule this signature is allowed to use.
    ///
    /// `RendererCache` is validated as a registered macOS named subtree with
    /// an explicit owner process guard, so an unrelated broad discovery rule
    /// cannot enable the relaxed cache contract.
    ///
    /// `OwnerGuardedBuildOutput` is granted by id, not by shape: the reviewed
    /// list is [`OWNER_GUARDED_BUILD_OUTPUT`], and a listed signature still has
    /// to be a build artifact removed by content or as a named unit, with a
    /// process guard, so
    /// editing the catalog entry into something else silently withdraws it.
    pub fn structured_state_policy(&self) -> StructuredStatePolicy {
        if self.artifact_kind == CacheArtifactKind::RendererCache
            && self.strategy == CleanStrategy::DeleteDirectory
        {
            StructuredStatePolicy::VerifiedRegenerableCache
        } else if OWNER_GUARDED_BUILD_OUTPUT.contains(&self.id.as_str())
            && self.artifact_kind == CacheArtifactKind::BuildArtifact
            && matches!(
                self.strategy,
                CleanStrategy::DeleteContents | CleanStrategy::DeleteDirectory
            )
            && !self.fail_if_running.is_empty()
        {
            StructuredStatePolicy::OwnerGuardedBuildOutput
        } else {
            StructuredStatePolicy::ProtectAll
        }
    }

    pub fn supports_current_platform(&self) -> bool {
        self.platforms.is_empty() || self.platforms.contains(&PlatformKind::current())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct SignatureManifest {
    #[serde(default)]
    pub signatures: Vec<Signature>,
}
