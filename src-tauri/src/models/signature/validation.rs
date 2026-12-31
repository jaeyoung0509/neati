//! The catalog invariants every signature meets before a scan may read it.
//!
//! One method per rule group, run in one order, so a manifest with several
//! mistakes always reports the same first one.

use super::*;

/// The reviewed contract of one relaxed renderer cache.
struct RendererContract {
    id: &'static str,
    path: &'static str,
    category: Category,
    family: CleanerFamily,
    owner: &'static str,
    /// Executables the entry has to name in `fail_if_running`.
    processes: &'static [&'static str],
    min_age_days: Option<u32>,
}

const CURSOR_PROCESSES: &[&str] = &[
    "Cursor",
    "Cursor Helper",
    "Cursor Helper (GPU)",
    "Cursor Helper (Renderer)",
    "Cursor Helper (Plugin)",
];
const BRAVE_PROCESSES: &[&str] = &[
    "Brave Browser",
    "Brave Browser Helper",
    "Brave Browser Helper (GPU)",
    "Brave Browser Helper (Renderer)",
    "Brave Browser Helper (Plugin)",
];
const CHROME_PROCESSES: &[&str] = &[
    "Google Chrome",
    "Google Chrome Helper",
    "Google Chrome Helper (Renderer)",
    "Google Chrome Helper (GPU)",
];
const HELP_VIEWER_PROCESSES: &[&str] = &["helpd"];

/// Each relaxed unit is named here as well as in the catalog. A new renderer
/// cache cannot inherit this policy by copying the artifact kind onto an
/// arbitrary application directory.
const RENDERER_CONTRACTS: &[RendererContract] = &[
RendererContract { id: "ai.cursor.renderer_cache", path: "~/Library/Application Support/Cursor/{Cache,CachedData,Code Cache,GPUCache,ShaderCache}", category: Category::Ai, family: CleanerFamily::Applications, owner: "Cursor", processes: CURSOR_PROCESSES, min_age_days: None, },
RendererContract { id: "system.brave.code_cache", path: "~/Library/Caches/BraveSoftware/Brave-Browser/*/Code Cache", category: Category::System, family: CleanerFamily::Applications, owner: "Brave Browser", processes: BRAVE_PROCESSES, min_age_days: Some(0), },
RendererContract { id: "system.brave.http_cache", path: "~/Library/Caches/BraveSoftware/Brave-Browser/*/Cache", category: Category::System, family: CleanerFamily::Applications, owner: "Brave Browser", processes: BRAVE_PROCESSES, min_age_days: Some(0), },
RendererContract { id: "system.chrome.http_cache", path: "~/Library/Caches/Google/Chrome/*/Cache", category: Category::System, family: CleanerFamily::Applications, owner: "Google Chrome", processes: CHROME_PROCESSES, min_age_days: Some(0), },
RendererContract { id: "system.chrome.code_cache", path: "~/Library/Caches/Google/Chrome/*/Code Cache", category: Category::System, family: CleanerFamily::Applications, owner: "Google Chrome", processes: CHROME_PROCESSES, min_age_days: Some(0), },
RendererContract { id: "system.helpd.generated_cache", path: "~/Library/Caches/com.apple.helpd/Generated", category: Category::System, family: CleanerFamily::System, owner: "Apple Help Viewer", processes: HELP_VIEWER_PROCESSES, min_age_days: None, },
RendererContract { id: "system.helpd.page_cache", path: "~/Library/Caches/com.apple.helpd/fsCachedData", category: Category::System, family: CleanerFamily::System, owner: "Apple Help Viewer", processes: HELP_VIEWER_PROCESSES, min_age_days: None, },
];

/// A broken invariant, stated without the signature's id.
type Rule = Result<(), String>;

impl Signature {
    /// Refuses a signature whose cleanup knowledge contradicts itself.
    ///
    /// These are catalog invariants, not user preferences: a signature that
    /// enumerates children without an age policy would delete active state, and
    /// one that claims a non-filesystem unit while declaring filesystem paths
    /// describes an operation the executor cannot carry out. Both are load-time
    /// errors so a bad manifest cannot reach a scan.
    pub fn validate(&self) -> Result<(), NeatiError> {
        self.identity_and_family()
            .and_then(|()| self.age_policy())
            .and_then(|()| self.unit_and_strategy())
            .and_then(|()| self.package_store())
            .and_then(|()| self.renderer_cache())
            .and_then(|()| self.paths_and_prefixes())
            .and_then(|()| self.stale_entries())
            .and_then(|()| self.guarded_executables())
            .and_then(|()| self.provider_action())
            .map_err(|message| {
                NeatiError::InvalidPlan(format!("Signature `{}` is invalid: {message}", self.id))
            })
    }

    /// Who the entry belongs to, and whether that family may delete this way.
    fn identity_and_family(&self) -> Rule {
        if self.deletion_disposition
            == Some(neati_core::domain::cleanup::DeletionDisposition::Trash)
        {
            return Err("All current cleanup operations permanently remove their authorized units; Trash disposition is unsupported".into());
        }
        if self.deletion_disposition.is_some()
            && !matches!(
                self.strategy,
                CleanStrategy::DeleteContents
                    | CleanStrategy::DeleteDirectory
                    | CleanStrategy::DeleteStaleContents
            )
        {
            return Err("deletion_disposition applies only to generic filesystem strategies; providers own their mutation channel".into());
        }

        if self.id.trim().is_empty() {
            return Err("the id is empty".to_string());
        }

        if self.family == CleanerFamily::Unclassified {
            return Err("the cleaner family is not declared (`family`)".to_string());
        }
        if !self.family.accepts_category(self.category) {
            return Err(format!(
                "cleaner family `{}` cannot publish into category `{}`",
                self.family.display_name(),
                self.category.display_name()
            ));
        }

        if self.family == CleanerFamily::PackageManagers
            && !matches!(
                self.strategy,
                CleanStrategy::ExternalCommand
                    | CleanStrategy::OwnerProvider
                    | CleanStrategy::LifecycleProvider
                    | CleanStrategy::Manual
            )
        {
            return Err(
                "a package-manager store must use an owner operation or remain manual; its family cannot authorize generic filesystem deletion"
                    .to_string(),
            );
        }
        if self.strategy == CleanStrategy::DockerPrune && self.family != CleanerFamily::Containers {
            return Err(
                "a container-runtime prune must belong to the containers cleaner family"
                    .to_string(),
            );
        }
        Ok(())
    }

    /// Enumerated units need an age policy; a fixed path or a provider cannot carry one.
    fn age_policy(&self) -> Rule {
        let kind = self.unit_kind();
        if matches!(
            kind,
            CleanupUnitKind::ChildNamespace | CleanupUnitKind::NamedSubtree
        ) && self.min_age_days.is_none()
            && self.artifact_kind != CacheArtifactKind::RendererCache
        {
            return Err(format!(
                "unit `{}` requires an age policy (`min_age_days`)",
                kind.display_name()
            ));
        }

        if self.min_age_days.is_some() {
            match kind {
                CleanupUnitKind::FixedPath => {
                    return Err(
                        "an age policy ages enumerated units, but the declared unit is the configured path itself"
                            .to_string(),
                    );
                }
                CleanupUnitKind::ProviderAction | CleanupUnitKind::ContainerResource => {
                    return Err(format!(
                        "unit `{}` cannot carry an age policy",
                        kind.display_name()
                    ));
                }
                CleanupUnitKind::ChildNamespace | CleanupUnitKind::NamedSubtree => {}
            }
        }
        Ok(())
    }

    /// The unit an entry declares is one its strategy can carry out.
    fn unit_and_strategy(&self) -> Rule {
        let kind = self.unit_kind();
        // A strategy that owns no host path and a declared unit that names one
        // describe different operations; either pairing is a catalog error.
        let strategy_kind = self.strategy_unit_kind();
        if (!kind.is_filesystem() || !strategy_kind.is_filesystem()) && kind != strategy_kind {
            return Err(format!(
                "unit `{}` cannot be carried out by strategy {:?} (which owns `{}`)",
                kind.display_name(),
                self.strategy,
                strategy_kind.display_name()
            ));
        }

        if !kind.is_filesystem() && !self.paths.is_empty() {
            return Err(format!(
                "unit `{}` owns no host path, but the signature declares paths",
                kind.display_name()
            ));
        }
        Ok(())
    }

    /// A shared package store is never generic filesystem cleanup.
    fn package_store(&self) -> Rule {
        // A package store is shared state whose layout, references, and locks
        // belong to its package manager. Generic recursion cannot prove which
        // entries are unused and is especially prone to scan/plan drift when
        // the store contains lockfiles or databases. Such stores must go
        // through a reviewed owner command or remain observation-only.
        if self.artifact_kind == CacheArtifactKind::PackageStore {
            if self.family != CleanerFamily::PackageManagers {
                return Err(
                    "a shared package store must belong to the package-managers cleaner family"
                        .to_string(),
                );
            }
            if matches!(
                self.strategy,
                CleanStrategy::DeleteContents
                    | CleanStrategy::DeleteDirectory
                    | CleanStrategy::DeleteStaleContents
            ) {
                return Err(
                    "a shared package store must use an owner provider/external command or remain manual; generic filesystem deletion is forbidden"
                        .to_string(),
                );
            }
        }
        Ok(())
    }

    /// A relaxed renderer cache matches its reviewed contract exactly.
    fn renderer_cache(&self) -> Rule {
        if self.artifact_kind != CacheArtifactKind::RendererCache {
            return Ok(());
        }
        if self.id == "system.chromium.additional_renderer_caches"
            && self.strategy == CleanStrategy::OwnerProvider
        {
            if self.provider_id.as_deref() != Some("chromium.additional_renderer_caches")
                || self.platforms.as_slice() != [PlatformKind::Macos]
                || !self.paths.is_empty()
                || self.risk != RiskTier::Rebuild
                || self.category != Category::System
                || self.family != CleanerFamily::Applications
                || self.owner != "Chromium browsers"
                || self.consequence.trim().is_empty()
            {
                return Err("the additional renderer provider must retain its exact registered macOS owner contract and no generic filesystem roots".into());
            }

            return Ok(());
        }
        let Some(contract) = RENDERER_CONTRACTS
            .iter()
            .find(|contract| contract.id == self.id)
        else {
            return Err("an unregistered renderer cache has no reviewed unit contract".to_string());
        };
        let owner_process_guard = contract.processes.iter().all(|required| {
            self.fail_if_running
                .iter()
                .any(|name| name.eq_ignore_ascii_case(required))
        });
        if self.family != contract.family
            || self.category != contract.category
            || self.risk != RiskTier::Rebuild
            || self.strategy != CleanStrategy::DeleteDirectory
            || self.platforms.as_slice() != [PlatformKind::Macos]
            || self.paths.len() != 1
            || self.paths[0] != contract.path
            || self.unit != Some(CleanupUnitKind::NamedSubtree)
            || self.min_age_days != contract.min_age_days
            || self.intensive_only
            || !owner_process_guard
            || self.owner != contract.owner
            || self.consequence.trim().is_empty()
        {
            return Err(
                "a renderer cache must name its registered macOS unit, use a whole-unit Rebuild deletion, state the owner process, and include a consequence"
                    .to_string(),
            );
        }
        Ok(())
    }

    /// Selectors and placeholders appear only where they are resolved.
    fn paths_and_prefixes(&self) -> Rule {
        // A selector is allowed in `paths` only: the scanner enumerates roots
        // from it, while an exclusion or a child prefix is matched against a
        // concrete name, where `*` would match nothing and silently fail to
        // protect what it names.
        for exclusion in &self.exclusions {
            if neati_platform::selector::contains_selector_syntax(exclusion) {
                return Err(format!(
                    "exclusion `{exclusion}` contains selector syntax; name the path or the entry instead"
                ));
            }
        }
        for prefix in self
            .include_prefixes
            .iter()
            .chain(self.exclude_prefixes.iter())
        {
            if neati_platform::selector::contains_selector_syntax(prefix) {
                return Err(format!(
                    "prefix `{prefix}` contains selector syntax; a prefix is a literal name fragment"
                ));
            }
        }

        for pattern in &self.paths {
            if pattern.contains('%') {
                return Err(format!(
                    "path `{pattern}` uses an environment spelling this build does not resolve; \
                     write it as ${{...}} (`${{USER_HOME}}`, `${{LOCAL_APP_DATA}}`, \
                     `${{ROAMING_APP_DATA}}`, `${{PROGRAM_FILES}}`, `${{PROGRAM_DATA}}`, \
                     `${{TEMP}}`, `${{SYSTEM_ROOT}}`, `${{DARWIN_USER_CACHE}}`) or as an absolute path"
                ));
            }
            neati_platform::selector::validate_pattern_syntax(pattern)?;
        }
        Ok(())
    }

    /// A stale-entry cleanup ages the entries inside a discovered unit.
    fn stale_entries(&self) -> Rule {
        let kind = self.unit_kind();
        if self.strategy == CleanStrategy::DeleteStaleContents {
            if self.min_age_days.is_none() {
                return Err(
                    "a stale-entry cleanup needs an age policy: without one it removes every \
                     entry it finds"
                        .to_string(),
                );
            }
            if !matches!(kind, CleanupUnitKind::ChildNamespace) {
                return Err(format!(
                    "a stale-entry cleanup ages the entries inside a discovered unit, but the \
                     declared unit is `{}`",
                    kind.display_name()
                ));
            }
        }
        Ok(())
    }

    /// A guarded executable is a name, never a path.
    fn guarded_executables(&self) -> Rule {
        for executable in &self.fail_if_running {
            if executable.trim().is_empty() {
                return Err("`fail_if_running` contains an empty executable name".to_string());
            }
            if executable.contains('/') || executable.contains('\\') {
                return Err(format!(
                    "`fail_if_running` entry `{executable}` is a path, not an executable name"
                ));
            }
        }
        Ok(())
    }

    /// A provider action names its provider and what it needs to run safely.
    fn provider_action(&self) -> Rule {
        // A provider action is exactly one reviewed operation, and the catalog
        // is where that operation is named. Declaring the id without the
        // strategy (or the strategy without an id) describes a target whose
        // carrying-out would have to be guessed, so both are refused.
        let names_a_provider = self
            .provider_id
            .as_deref()
            .is_some_and(|provider_id| !provider_id.trim().is_empty());
        match self.strategy {
            CleanStrategy::LifecycleProvider => {
                if !names_a_provider {
                    return Err(
                        "a lifecycle provider action must name the provider that performs it \
                         (`provider_id`)"
                            .to_string(),
                    );
                }
                if self.platforms.is_empty() {
                    return Err(
                        "a lifecycle provider action must declare the platforms it runs on"
                            .to_string(),
                    );
                }
            }
            CleanStrategy::OwnerProvider => {
                if !names_a_provider {
                    return Err(
                        "an owner-scoped provider entry must name the provider that enumerates \
                         and removes its units (`provider_id`)"
                            .to_string(),
                    );
                }
                if self.platforms.is_empty() {
                    return Err(
                        "an owner-scoped provider entry must declare the platforms it runs on"
                            .to_string(),
                    );
                }
                // The provider consults the process table before it reads or
                // mutates its store, and the executables it consults are the
                // ones the catalog names. An entry that names none would ask a
                // provider to prove its owner is idle with nothing to look for.
                if self.fail_if_running.is_empty() {
                    return Err(
                        "an owner-scoped provider entry must declare the executables whose \
                         running state makes its store unsafe to touch (`fail_if_running`)"
                            .to_string(),
                    );
                }
            }
            _ => {
                if self.provider_id.is_some() {
                    return Err(format!(
                        "`provider_id` is declared but strategy {:?} is not a reviewed provider action",
                        self.strategy
                    ));
                }
            }
        }
        Ok(())
    }
}
