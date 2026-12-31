//! Owner-scoped cleanup providers.
//!
//! A lifecycle-aware provider ([`crate::cleaner::providers`]) performs one
//! whole-store action: it owns the entire object, so a probe and an action are
//! all it can say. An owner-scoped provider owns a *store of units* — Cargo's
//! registry cache is one directory per registry index, each holding downloaded
//! archives — and it enumerates them, states which ones it may remove, and
//! re-derives both facts when it acts.
//!
//! The difference matters because of what a signature is: it identifies a
//! candidate owner and a scope, not a deletion permission. Nothing here turns a
//! registered signature into filesystem authority. A unit reaches a mutation
//! only through the provider that enumerated it, matched against the selection
//! the user made from the scan those very units produced.
//!
//! What every provider must answer, and what none of them may do:
//!
//! * **scan** — resolve its own root from the [`PlatformEnvironment`], read the
//!   store, and report every unit it found with the bytes a measurement
//!   observed. A unit it cannot verify is reported as blocked, never dropped;
//! * **prepare** — re-read the store, match the selection against what it found
//!   now, and capture an identity for each unit it authorizes. A selection it
//!   cannot verify is refused by name;
//! * **execute** — re-verify each authorized unit and each entry inside it
//!   immediately before removing it, and report what its own verification
//!   observed afterwards.
//!
//! None of them falls back: a provider that fails reports its own status, and
//! it cannot degrade into a filesystem delete, because the operation it was
//! classified into carries no path to delete through and the registry refuses
//! an id that no build implements.

pub mod browser;
pub mod cargo;
#[cfg(target_os = "macos")]
mod cocoapods;
#[cfg(target_os = "macos")]
mod corepack;
#[cfg(target_os = "macos")]
pub mod dotslash;
#[cfg(target_os = "macos")]
mod github_cli;
#[cfg(target_os = "macos")]
mod google_updater;
#[cfg(target_os = "macos")]
pub mod homebrew;
#[cfg(target_os = "macos")]
pub mod homebrew_cleanup;
mod node_temp;
mod prepare;
#[cfg(test)]
mod prepare_cases;
pub mod reviewed_cache;
mod scan_context;
mod scan_run;
#[cfg(target_os = "macos")]
pub mod tool_cleanup;

pub use scan_context::{OwnerScanContext, ProcessView, ProviderProgress};
pub use scan_run::{OwnerScan, OWNER_PROVIDER_LANES};

use crate::models::{
    derive_cleanup_disposition, CacheManagementMode, CacheSizeSemantics, CleanStrategy,
    CleanupUnit, CleanupUnitKind, DispositionFacts, EligibilityGate, EntryKind, FileSize,
    ObservationQuality, OwnerProviderRefusal, OwnerProviderSelection, OwnerProviderUnit,
    OwnerStoreObservation, OwnerUnitObservation, OwnerUnitState, PlatformKind, ProviderRestriction,
    ScanItem, Signature,
};
use crate::signatures::SignatureRegistry;
use neati_core::domain::cleanup::{
    CleanFailureReason, OwnerProviderAuthorization, OwnerProviderExecution, OwnerUnitRefusal,
};
use neati_platform::PlatformEnvironment;
use std::collections::BTreeMap;
use std::sync::Arc;

/// One reviewed provider of an owner-managed store.
///
/// `scan`, `prepare`, and `execute` all take the environment for the same
/// reason every other layer does: a provider that names a root must resolve it
/// through the environment the scan was produced with, never through the
/// running process's own profile. The process guard travels in as an argument
/// rather than being read from the process table here, because the catalog is
/// what states which executables make a store unsafe to touch.
pub trait OwnerScopedProvider: Send + Sync {
    /// The stable id the catalog names, unique within this build.
    fn id(&self) -> &'static str;

    /// The platforms this build implements the provider for.
    fn platforms(&self) -> &'static [PlatformKind];

    /// What removing one of this provider's units does, in the words the user
    /// is shown before it runs. It states the consequence, not the benefit.
    fn consequence(&self) -> &'static str;

    /// Whether removing one of its units needs explicit confirmation.
    fn requires_confirmation(&self) -> bool;

    fn deletion_disposition(&self) -> neati_core::domain::cleanup::DeletionDisposition {
        neati_core::domain::cleanup::DeletionDisposition::PermanentDelete
    }

    /// A short label for one unit; its opaque key remains the authorization identity.
    fn unit_label(&self, unit: &OwnerUnitObservation) -> String {
        unit.path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| unit.unit_key.clone())
    }

    /// Reads the store and reports every unit it owns.
    ///
    /// A guard whose executables are running, or whose state cannot be read,
    /// refuses the whole store: a provider that cannot prove its owner is idle
    /// must not enumerate a store its owner may be writing.
    fn scan(
        &self,
        environment: &PlatformEnvironment,
        guard: &neati_core::domain::cleanup::RunningProcessPolicy,
    ) -> OwnerStoreObservation;

    /// The inventory a scan runs (#493).
    ///
    /// The context lends the scan's process snapshot, its batched open-file
    /// verdicts, its cancellation and a progress channel; a provider that
    /// reads them answers what [`scan`](Self::scan) answers without probing
    /// the process table again. Diagnostics spans never carry authorization
    /// or paths. The default preserves the provider's ordinary observation.
    fn scan_in(
        &self,
        environment: &PlatformEnvironment,
        guard: &neati_core::domain::cleanup::RunningProcessPolicy,
        _context: &OwnerScanContext<'_>,
        _spans: &mut Vec<neati_core::domain::scan::ScanSpan>,
    ) -> OwnerStoreObservation {
        self.scan(environment, guard)
    }

    /// Builds the private authorization for the selected units.
    ///
    /// The selection is a claim about the scan, not authority: the provider
    /// re-reads its store and authorizes only what it can verify now. Selections
    /// it refuses are named in the returned error rather than silently dropped.
    fn prepare(
        &self,
        environment: &PlatformEnvironment,
        guard: &neati_core::domain::cleanup::RunningProcessPolicy,
        selections: &[OwnerProviderSelection],
    ) -> Result<OwnerProviderAuthorization, OwnerProviderRefusal>;

    /// Performs the authorized removals and verifies each one.
    fn execute(
        &self,
        environment: &PlatformEnvironment,
        authorization: &OwnerProviderAuthorization,
    ) -> OwnerProviderExecution;
}

/// One catalog entry's provider, as a scan runs it.
struct ScanJob<'r> {
    signature: &'r Signature,
    provider: &'r Arc<dyn OwnerScopedProvider>,
    provider_id: &'r str,
}

/// What one provider's inventory produced inside a scan.
struct ScanOutcome {
    observation: OwnerStoreObservation,
    spans: Vec<neati_core::domain::scan::ScanSpan>,
    /// The scan had been stopped by the time the inventory ended.
    stopped: bool,
}

/// The owner-scoped providers this build implements, keyed by the id the
/// catalog names.
///
/// Built once at the composition root and shared by the scan (which enumerates
/// units) and the executor (which performs the reviewed removal), so the two
/// cannot disagree about which providers exist or what they own.
pub struct OwnerProviderRegistry {
    providers: BTreeMap<&'static str, Arc<dyn OwnerScopedProvider>>,
}

impl OwnerProviderRegistry {
    /// The providers a user's installation actually ships.
    ///
    /// The ports they need are injected rather than reached for: the process
    /// table belongs to `cleaner::process_guard`, the allocated-size
    /// measurement to `scanner::size`, and neither is re-implemented here.
    pub fn native(
        process: Arc<dyn neati_core::domain::cleanup::RunningProcessProbe>,
        measuring: Arc<dyn neati_core::domain::cleanup::OwnerUnitMeasurer>,
    ) -> Self {
        let trash: Arc<dyn neati_platform::RemovalBackend> =
            Arc::new(neati_platform::NativeRemovalBackend);
        #[cfg(target_os = "macos")]
        let homebrew = Arc::new(homebrew::HomebrewDownloadsProvider::new(
            process.clone(),
            measuring.clone(),
        ));
        #[cfg(target_os = "macos")]
        let homebrew_cleanup = Arc::new(homebrew_cleanup::HomebrewCleanupProvider::native(
            process.clone(),
        ));
        #[cfg(target_os = "macos")]
        let dotslash = Arc::new(dotslash::DotSlashArtifactsProvider::new(
            process.clone(),
            measuring.clone(),
            trash.clone(),
        ));
        let mut providers: Vec<Arc<dyn OwnerScopedProvider>> = vec![
            #[cfg(target_os = "macos")]
            Arc::new(tool_cleanup::ToolCleanupProvider::native(
                tool_cleanup::ToolCacheKind::Corepack,
                process.clone(),
            )),
            #[cfg(target_os = "macos")]
            Arc::new(tool_cleanup::ToolCleanupProvider::native(
                tool_cleanup::ToolCacheKind::GithubCli,
                process.clone(),
            )),
            #[cfg(target_os = "macos")]
            Arc::new(tool_cleanup::ToolCleanupProvider::native(
                tool_cleanup::ToolCacheKind::Cocoapods,
                process.clone(),
            )),
            #[cfg(target_os = "macos")]
            Arc::new(tool_cleanup::ToolCleanupProvider::native(
                tool_cleanup::ToolCacheKind::Swiftpm,
                process.clone(),
            )),
            #[cfg(target_os = "macos")]
            Arc::new(tool_cleanup::ToolCleanupProvider::native(
                tool_cleanup::ToolCacheKind::Conda,
                process.clone(),
            )),
            #[cfg(target_os = "macos")]
            Arc::new(tool_cleanup::ToolCleanupProvider::native(
                tool_cleanup::ToolCacheKind::Mise,
                process.clone(),
            )),
            Arc::new(browser::ChromiumCacheProvider::new(
                browser::BrowserCacheKind::ComponentDownloads,
                process.clone(),
                measuring.clone(),
                trash.clone(),
            )),
            Arc::new(browser::ChromiumCacheProvider::new(
                browser::BrowserCacheKind::OfflineCacheStorage,
                process.clone(),
                measuring.clone(),
                trash.clone(),
            )),
            Arc::new(browser::ChromiumCacheProvider::new(
                browser::BrowserCacheKind::RendererCaches,
                process.clone(),
                measuring.clone(),
                trash.clone(),
            )),
            Arc::new(cargo::CargoRegistryArchiveProvider::new(
                process.clone(),
                measuring.clone(),
            )),
            Arc::new(cargo::CargoRegistrySourceProvider::new(
                process.clone(),
                measuring.clone(),
            )),
            Arc::new(cargo::CargoGitProvider::new(
                process.clone(),
                measuring.clone(),
            )),
        ];
        use neati_core::domain::cleanup::reviewed_cache::ReviewedCacheKind;
        for kind in [
            ReviewedCacheKind::EditorOffline,
            ReviewedCacheKind::NodeHeaders,
            ReviewedCacheKind::ElectronArchives,
            ReviewedCacheKind::ShellCompletions,
            ReviewedCacheKind::GoogleUpdaterLogs,
            ReviewedCacheKind::GoogleUpdaterDownloads,
            ReviewedCacheKind::GradleMarkers,
            ReviewedCacheKind::CodexStaging,
            ReviewedCacheKind::UpdaterStaging,
            ReviewedCacheKind::IdeIndexes,
            ReviewedCacheKind::MailDownloads,
            ReviewedCacheKind::MessagesPreviews,
            ReviewedCacheKind::AbandonedDownloads,
            ReviewedCacheKind::NodeCompileCache,
        ] {
            providers.push(Arc::new(reviewed_cache::ReviewedCacheProvider::new(
                kind,
                process.clone(),
                measuring.clone(),
                trash.clone(),
            )));
        }
        #[cfg(target_os = "macos")]
        let providers = {
            let mut providers = providers;
            providers.push(homebrew);
            providers.push(homebrew_cleanup);
            providers.push(dotslash);
            providers
        };
        Self::new(providers)
    }

    /// A registry over an explicit provider list, for tests and adapters.
    pub fn new(providers: Vec<Arc<dyn OwnerScopedProvider>>) -> Self {
        let mut map = BTreeMap::new();
        for provider in providers {
            let previous = map.insert(provider.id(), provider);
            debug_assert!(
                previous.is_none(),
                "two owner providers registered the same id; the catalog could not tell them apart"
            );
        }
        Self { providers: map }
    }

    /// The ids this build implements, in a deterministic order.
    pub fn implemented_ids(&self) -> Vec<&'static str> {
        self.providers.keys().copied().collect()
    }

    pub fn get(&self, provider_id: &str) -> Option<&Arc<dyn OwnerScopedProvider>> {
        self.providers.get(provider_id)
    }

    /// Enumerates the units the catalog's owner-provider entries cover.
    ///
    /// Every fact on an item comes from a stated source: the catalog owns the
    /// name, category, risk tier, owner, and description; the provider owns the
    /// units, the bytes its measurement observed, and the consequence text. No
    /// unit bypasses disposition: ready disposable downloads can be selected
    /// automatically, while stateful operations require review. The owner
    /// provider remains the only executor of its units.
    pub fn scan_items(
        &self,
        registry: &SignatureRegistry,
        category: crate::models::Category,
        intensive_cleanup: bool,
        excluded_signatures: &[String],
        environment: &PlatformEnvironment,
    ) -> Vec<ScanItem> {
        self.scan_items_in(
            registry,
            category,
            intensive_cleanup,
            excluded_signatures,
            environment,
            &OwnerScan::unscanned(&crate::models::NeverCancelled),
            &mut Vec::new(),
            &crate::scanner::NoRootProgress,
        )
    }

    /// Enumerates the units for one scan (#493).
    ///
    /// The scan lends its process snapshot, batched open-file verdicts and
    /// cancellation; providers run at most `scan.lanes` at a time on the
    /// scan's pool, and each one's start and long steps are reported through
    /// `progress` on the calling thread while it runs. The items, their order
    /// and the spans are those of running the providers one after another in
    /// catalog order: a provider that finished after the scan was stopped,
    /// and every provider after it, contributes no items.
    #[allow(clippy::too_many_arguments)]
    pub fn scan_items_in(
        &self,
        registry: &SignatureRegistry,
        category: crate::models::Category,
        intensive_cleanup: bool,
        excluded_signatures: &[String],
        environment: &PlatformEnvironment,
        scan: &OwnerScan<'_>,
        spans: &mut Vec<neati_core::domain::scan::ScanSpan>,
        progress: &dyn crate::scanner::RootProgressSink,
    ) -> Vec<ScanItem> {
        let jobs = self.scan_jobs(registry, category, intensive_cleanup, excluded_signatures);
        let run = |job: &ScanJob<'_>, progress: &dyn ProviderProgress| {
            let guard = job.signature.process_guard();
            let context = scan.context(&job.signature.id, progress);
            let started = std::time::Instant::now();
            let mut spans = Vec::new();
            let observation = job
                .provider
                .scan_in(environment, &guard, &context, &mut spans);
            spans.push(neati_core::domain::scan::ScanSpan {
                source_id: job.signature.id.clone(),
                duration_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
            });
            ScanOutcome {
                observation,
                spans,
                stopped: scan.cancellation.is_cancelled(),
            }
        };
        let mut outcomes: Vec<Option<ScanOutcome>> = jobs.iter().map(|_| None).collect();
        let mut focus = scan_run::ProgressFocus::default();
        let announce = |(index, location): (usize, std::path::PathBuf)| {
            progress.root_started(jobs[index].signature, &location);
        };
        scan_run::run_in_lanes(
            &jobs,
            scan.pool,
            scan.lanes,
            scan.cancellation,
            &run,
            &mut |report| match report {
                scan_run::Report::Started(index) => announce(focus.started(
                    index,
                    std::path::PathBuf::from(format!("provider://{}", jobs[index].provider_id)),
                )),
                scan_run::Report::Location(index, location) => {
                    announce(focus.moved(index, location))
                }
                scan_run::Report::Finished(index, outcome) => {
                    outcomes[index] = outcome;
                    if let Some(next) = focus.finished(index) {
                        announce(next);
                    }
                }
            },
        );

        let mut items = Vec::new();
        for (job, outcome) in jobs.iter().zip(outcomes) {
            // Serial order decides: a provider the stopped scan never started
            // ends the pass, and one that finished after the stop reports its
            // timing but none of its units.
            let Some(outcome) = outcome else {
                break;
            };
            spans.extend(outcome.spans);
            if outcome.stopped {
                break;
            }
            let (signature, provider, provider_id) = (job.signature, job.provider, job.provider_id);
            let observation = outcome.observation;
            let gate = signature.eligibility_gate(intensive_cleanup);
            if !observation.status.is_ready() {
                crate::diagnostics::log_error(
                    "cleanup",
                    &format!(
                        "Owner provider `{provider_id}` reported {}: {}",
                        observation.status.display_name(),
                        observation
                            .detail
                            .as_deref()
                            .unwrap_or("the store could not be enumerated")
                    ),
                );
            }
            let projection_started = std::time::Instant::now();
            items.extend(Self::items_for(
                signature,
                provider.as_ref(),
                &observation,
                gate,
            ));
            spans.push(neati_core::domain::scan::ScanSpan {
                source_id: format!("{}.item_projection", signature.id),
                duration_ms: projection_started
                    .elapsed()
                    .as_millis()
                    .min(u128::from(u64::MAX)) as u64,
            });
        }
        items
    }

    /// The catalog's owner-provider entries for one category that this build
    /// can run on this host, in catalog order.
    fn scan_jobs<'r>(
        &'r self,
        registry: &'r SignatureRegistry,
        category: crate::models::Category,
        intensive_cleanup: bool,
        excluded_signatures: &[String],
    ) -> Vec<ScanJob<'r>> {
        let mut jobs = Vec::new();
        for signature in registry.by_category_for_mode(category, intensive_cleanup) {
            let Some(provider_id) = signature.provider_id.as_deref() else {
                continue;
            };
            if signature.strategy != CleanStrategy::OwnerProvider {
                continue;
            }
            if excluded_signatures.iter().any(|id| id == &signature.id) {
                continue;
            }
            let Some(provider) = self.providers.get(provider_id) else {
                crate::diagnostics::log_error(
                    "cleanup",
                    &format!(
                        "Signature `{}` names owner provider `{provider_id}`, which this build does not implement; nothing was enumerated",
                        signature.id
                    ),
                );
                continue;
            };
            // The host decides, not the environment's stated flavor: a
            // simulated Windows profile on a machine with no Windows shell
            // cannot act on a Windows store, and the catalog's own platform
            // gate reads the same fact.
            if !provider.platforms().contains(&PlatformKind::current()) {
                continue;
            }
            jobs.push(ScanJob {
                signature,
                provider,
                provider_id,
            });
        }
        jobs
    }

    /// Builds the private authorization for the units the caller selected.
    ///
    /// The signature is looked up again rather than trusted from the item, so a
    /// plan states the catalog entry its authorization came from, and a
    /// provider the catalog does not name is refused instead of being resolved
    /// from whatever is registered.
    pub fn prepare(
        &self,
        registry: &SignatureRegistry,
        signature_id: &str,
        selections: &[OwnerProviderSelection],
        environment: &PlatformEnvironment,
    ) -> Result<OwnerProviderAuthorization, OwnerProviderRefusal> {
        let Some(signature) = registry.get(signature_id) else {
            return Err(OwnerProviderRefusal::new(
                crate::models::ProviderStatus::Unsupported,
                format!("No catalog entry `{signature_id}` authorizes this store"),
            ));
        };
        let Some(provider_id) = signature.provider_id.as_deref() else {
            return Err(OwnerProviderRefusal::new(
                crate::models::ProviderStatus::Unsupported,
                format!("Catalog entry `{signature_id}` names no owner provider"),
            ));
        };
        let Some(provider) = self.providers.get(provider_id) else {
            return Err(OwnerProviderRefusal::new(
                crate::models::ProviderStatus::Unsupported,
                format!(
                    "No provider in this build implements `{provider_id}`; the reviewed action cannot be carried out"
                ),
            ));
        };
        if !provider.platforms().contains(&PlatformKind::current()) {
            return Err(OwnerProviderRefusal::new(
                crate::models::ProviderStatus::Unsupported,
                format!("Provider `{provider_id}` has no adapter on this platform"),
            ));
        }
        let guard = signature.process_guard();
        let mut owner_plan = provider.prepare(environment, &guard, selections)?;
        owner_plan.signature_id = signature.id.clone();
        owner_plan.provider_id = provider_id.to_string();
        owner_plan.risk = signature.risk;
        owner_plan.process_guard = guard;
        owner_plan.requires_confirmation = provider.requires_confirmation();
        owner_plan.deletion_disposition = provider.deletion_disposition();
        Ok(owner_plan)
    }

    /// Performs the action the plan authorized and returns what the provider
    /// verified.
    ///
    /// An id nothing implements is a plan that cannot be carried out, and it is
    /// reported per unit rather than degrading into another operation.
    pub fn execute(
        &self,
        authorization: &OwnerProviderAuthorization,
        environment: &PlatformEnvironment,
    ) -> OwnerProviderExecution {
        let provider_id = authorization.provider_id.as_str();
        let Some(provider) = self.providers.get(provider_id) else {
            return OwnerProviderExecution {
                units: authorization
                    .units
                    .iter()
                    .map(|unit| {
                        neati_core::domain::cleanup::OwnerUnitOutcome::refused(
                            unit.item_id.clone(),
                            unit.unit_key.clone(),
                            crate::models::ProviderStatus::Unsupported,
                            format!(
                                "No provider in this build implements `{provider_id}`; the reviewed action cannot be carried out"
                            ),
                        )
                    })
                    .collect(),
            };
        };
        if authorization.deletion_disposition != provider.deletion_disposition() {
            return OwnerProviderExecution {
                units: authorization
                    .units
                    .iter()
                    .map(|unit| {
                        neati_core::domain::cleanup::OwnerUnitOutcome::refused(
                            unit.item_id.clone(),
                            unit.unit_key.clone(),
                            crate::models::ProviderStatus::Blocked,
                            "The provider mutation channel changed since preparation",
                        )
                    })
                    .collect(),
            };
        }
        provider.execute(environment, authorization)
    }

    /// Builds the scan items one store observation describes.
    fn items_for(
        signature: &Signature,
        provider: &dyn OwnerScopedProvider,
        observation: &OwnerStoreObservation,
        gate: EligibilityGate,
    ) -> Vec<ScanItem> {
        if !observation.status.is_ready() {
            // A store that could not be enumerated is still inventoried: the
            // interface shows the location and the provider's own reason
            // instead of an empty category.
            return vec![Self::item_for_store(signature, provider, observation, gate)];
        }
        // Candidate units are sorted by key so two scans of an unchanged store
        // produce the same item order whatever order the filesystem reports.
        let mut units: Vec<&OwnerUnitObservation> = observation.units.iter().collect();
        units.sort_by(|left, right| left.unit_key.cmp(&right.unit_key));
        units
            .into_iter()
            .map(|unit| Self::item_for_unit(signature, provider, observation, unit, gate))
            .collect()
    }

    /// The item for a store the provider could not enumerate at all.
    fn item_for_store(
        signature: &Signature,
        provider: &dyn OwnerScopedProvider,
        observation: &OwnerStoreObservation,
        gate: EligibilityGate,
    ) -> ScanItem {
        let location = observation
            .root
            .as_ref()
            .map(|root| root.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("provider://{}", provider.id()));
        let reason = observation
            .detail
            .clone()
            .unwrap_or_else(|| observation.status.display_name().to_string());
        Self::item(
            signature,
            provider,
            gate,
            None,
            &location,
            &location,
            &location,
            FileSize::default(),
            0,
            ObservationQuality::Unavailable,
            Some(reason),
        )
        .with_inspection_issue(observation.inspection_issue)
    }

    /// The item for one enumerated unit.
    fn item_for_unit(
        signature: &Signature,
        provider: &dyn OwnerScopedProvider,
        observation: &OwnerStoreObservation,
        unit: &OwnerUnitObservation,
        gate: EligibilityGate,
    ) -> ScanItem {
        let root = observation
            .root
            .as_ref()
            .map(|root| root.to_string_lossy().into_owned())
            .unwrap_or_else(|| unit.path.to_string_lossy().into_owned());
        let unit_path = unit.path.to_string_lossy().into_owned();
        let name = format!("{} ({})", signature.name, provider.unit_label(unit));
        let size = FileSize::new(unit.logical_bytes, Some(unit.allocated_bytes));
        // A unit whose measurement could not read everything is reported with
        // the bytes it did read and the provider's own explanation. Its state
        // still decides whether a plan may touch it.
        let (quality, reason) = match (unit.state, unit.detail.clone()) {
            (OwnerUnitState::Ready, _) => (ObservationQuality::Fresh, None),
            (OwnerUnitState::Recent | OwnerUnitState::Refused | OwnerUnitState::InUse, _) => {
                (ObservationQuality::Fresh, None)
            }
            (OwnerUnitState::Advisory, detail) => (ObservationQuality::Fresh, detail),
            (OwnerUnitState::Blocked, detail) => (
                ObservationQuality::Unavailable,
                detail.or_else(|| Some("the provider refused this unit".to_string())),
            ),
        };
        Self::item(
            signature,
            provider,
            gate,
            Some(unit),
            &name,
            &root,
            &unit_path,
            size,
            unit.entry_count as usize,
            quality,
            reason,
        )
        .with_inspection_issue(unit.inspection_issue)
    }

    #[allow(clippy::too_many_arguments)]
    fn item(
        signature: &Signature,
        provider: &dyn OwnerScopedProvider,
        gate: EligibilityGate,
        unit: Option<&OwnerUnitObservation>,
        name: &str,
        root: &str,
        path: &str,
        size: FileSize,
        file_count: usize,
        quality: ObservationQuality,
        incomplete_reason: Option<String>,
    ) -> ScanItem {
        let mut cache_metadata = signature.cache_metadata();
        cache_metadata.consequence = provider.consequence().to_string();
        if unit.is_some_and(|unit| {
            !matches!(unit.state, OwnerUnitState::Ready | OwnerUnitState::InUse)
        }) {
            // Advisory and blocked units report bytes nothing may remove, so
            // the estimate is what was observed rather than what is
            // reclaimable; a partial measurement says so as well.
            cache_metadata.size_semantics = CacheSizeSemantics::Informational;
        }
        // A provider that refuses to remove a unit states that about the unit,
        // and its answer is the one that describes what may be done: an entry
        // whose catalog tier is cleanable still owns only those units its
        // provider is willing to remove.
        if unit.is_some_and(|unit| unit.state == OwnerUnitState::Advisory) {
            cache_metadata.management_mode = CacheManagementMode::Advisory;
        }
        let provider_restriction = unit.and_then(|unit| {
            let detail = unit
                .detail
                .clone()
                .unwrap_or_else(|| unit.state.display_name().into());
            match unit.state {
                OwnerUnitState::Recent => Some(ProviderRestriction::Recent(detail)),
                OwnerUnitState::Refused => Some(ProviderRestriction::Refused(detail)),
                _ => None,
            }
        });
        let disposition = derive_cleanup_disposition(
            DispositionFacts::new(
                signature.risk,
                quality,
                &cache_metadata,
                &size,
                incomplete_reason.as_deref(),
            )
            .with_gate(gate)
            .with_running_owner(unit.is_some_and(|unit| unit.state == OwnerUnitState::InUse))
            .with_lifecycle_provider_action(true)
            .with_confirmation_requirement(provider.requires_confirmation())
            .with_provider_restriction(provider_restriction.as_ref()),
        );
        let id = match unit {
            Some(unit) => format!("{}.{}", signature.id, unit.unit_key),
            None => signature.id.clone(),
        };
        let is_selected = disposition.eligibility.is_auto_cleanable()
            && disposition.cleanable_bytes.is_some_and(|bytes| bytes > 0);
        ScanItem {
            id: id.clone(),
            signature_id: signature.id.clone(),
            name: name.to_string(),
            category: signature.category,
            risk: signature.risk,
            path: path.to_string(),
            size,
            file_count,
            description: signature.description.clone(),
            cache_metadata,
            disposition,
            unit: CleanupUnit::new(
                CleanupUnitKind::ProviderAction,
                root.to_string(),
                path.to_string(),
            ),
            ownership: signature.ownership(),
            age: None,
            stale: None,
            structured_state: None,
            provider_restriction,
            retained: None,
            entry_kind: EntryKind::Directory,
            gate,
            owner_running: unit.is_some_and(|unit| unit.state == OwnerUnitState::InUse),
            lifecycle_provider_action: true,
            requires_confirmation: provider.requires_confirmation(),
            overlaps: Vec::new(),
            is_selected,
            last_modified: None,
            exists: observation_exists(unit),
            quality,
            inspection_issue: None,
            incomplete_reason,
            skipped_entry_count: 0,
        }
    }
}

/// Whether an item describes something that exists right now.
///
/// A store that could not be enumerated states nothing about its own
/// existence, so only a unit the provider enumerated claims to exist.
fn observation_exists(unit: Option<&OwnerUnitObservation>) -> bool {
    unit.is_some()
}

/// The typed reason a provider refusal maps to, so the interface derives its
/// copy from the outcome rather than from the provider's prose.
pub fn refusal_reason(status: crate::models::ProviderStatus) -> CleanFailureReason {
    match status {
        crate::models::ProviderStatus::PrerequisiteNotMet => CleanFailureReason::InUse,
        crate::models::ProviderStatus::Unsupported => CleanFailureReason::ProviderUnavailable,
        crate::models::ProviderStatus::Blocked => CleanFailureReason::ProviderRefused,
        crate::models::ProviderStatus::Failed => CleanFailureReason::ProviderRefused,
        crate::models::ProviderStatus::PartiallyCleaned
        | crate::models::ProviderStatus::Cleaned
        | crate::models::ProviderStatus::Ready => CleanFailureReason::Unknown,
    }
}

/// The item-scoped refusal a provider's unit refusal projects to.
pub fn unit_refusal_preview(refusal: &OwnerUnitRefusal) -> crate::models::PlanRefusalPreview {
    crate::models::PlanRefusalPreview {
        item_id: refusal.item_id.clone(),
        name: refusal.item_name.clone(),
        reason: refusal.reason,
        message: refusal.detail.clone(),
    }
}

/// The item a reviewable unit is presented as, for callers that already hold
/// the unit rather than the scan item.
pub fn selection_from_item(item: &ScanItem) -> OwnerProviderSelection {
    OwnerProviderSelection {
        item_id: item.id.clone(),
        name: item.name.clone(),
        path: std::path::PathBuf::from(&item.path),
        expected_bytes: item.cleanable_bytes(),
    }
}

/// The unit a plan authorizes, built from the reviewable observation.
pub fn plan_unit(
    item_id: &str,
    name: &str,
    root: &std::path::Path,
    unit: &OwnerUnitObservation,
    identity: neati_core::domain::identity::CleanupIdentity,
) -> OwnerProviderUnit {
    OwnerProviderUnit {
        item_id: item_id.to_string(),
        unit_key: unit.unit_key.clone(),
        name: name.to_string(),
        root: root.to_path_buf(),
        path: unit.path.clone(),
        identity,
        expected_bytes: unit.allocated_bytes,
        entry_count: unit.entry_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Category, CleanStrategy, RiskTier, Signature};
    use crate::signatures::SignatureRegistry;
    use neati_core::domain::cleanup::{
        OwnerProviderRefusal, OwnerProviderSelection, OwnerStoreObservation, OwnerUnitObservation,
        OwnerUnitOutcome, ProviderStatus, RunningProcessPolicy,
    };
    use neati_platform::path_algebra::PathFlavor;
    use std::path::PathBuf;

    struct StatedProvider {
        id: &'static str,
        store: OwnerStoreObservation,
        prepared: Option<OwnerProviderAuthorization>,
        refusal: Option<OwnerProviderRefusal>,
        executed: OwnerProviderExecution,
    }

    impl StatedProvider {
        fn enumerating(id: &'static str, units: Vec<OwnerUnitObservation>) -> Self {
            Self {
                id,
                store: OwnerStoreObservation::ready(Some(PathBuf::from("/store")), units),
                prepared: None,
                refusal: None,
                executed: OwnerProviderExecution::default(),
            }
        }

        fn refusing(id: &'static str, status: ProviderStatus, detail: &str) -> Self {
            Self {
                id,
                store: OwnerStoreObservation::refused(
                    status,
                    Some(PathBuf::from("/store")),
                    detail.to_string(),
                ),
                prepared: None,
                refusal: None,
                executed: OwnerProviderExecution::default(),
            }
        }

        fn shared(self) -> Arc<dyn OwnerScopedProvider> {
            Arc::new(self)
        }
    }

    impl OwnerScopedProvider for StatedProvider {
        fn id(&self) -> &'static str {
            self.id
        }

        fn platforms(&self) -> &'static [PlatformKind] {
            static PLATFORMS: [PlatformKind; 3] = [
                PlatformKind::Macos,
                PlatformKind::Windows,
                PlatformKind::Linux,
            ];
            &PLATFORMS
        }

        fn consequence(&self) -> &'static str {
            "The stated store's units are removed, and this cannot be undone."
        }

        fn requires_confirmation(&self) -> bool {
            true
        }

        fn scan(
            &self,
            _environment: &PlatformEnvironment,
            _guard: &RunningProcessPolicy,
        ) -> OwnerStoreObservation {
            self.store.clone()
        }

        fn prepare(
            &self,
            _environment: &PlatformEnvironment,
            _guard: &RunningProcessPolicy,
            _selections: &[OwnerProviderSelection],
        ) -> Result<OwnerProviderAuthorization, OwnerProviderRefusal> {
            match (&self.prepared, &self.refusal) {
                (Some(authorization), _) => Ok(authorization.clone()),
                (None, Some(refusal)) => Err(refusal.clone()),
                (None, None) => Ok(OwnerProviderAuthorization {
                    deletion_disposition:
                        neati_core::domain::cleanup::DeletionDisposition::PermanentDelete,
                    signature_id: String::new(),
                    provider_id: self.id.to_string(),
                    risk: RiskTier::Rebuild,
                    units: Vec::new(),
                    refusals: Vec::new(),
                    process_guard: RunningProcessPolicy::none(),
                    requires_confirmation: true,
                }),
            }
        }

        fn execute(
            &self,
            _environment: &PlatformEnvironment,
            _authorization: &OwnerProviderAuthorization,
        ) -> OwnerProviderExecution {
            self.executed.clone()
        }
    }

    fn catalog_signature() -> Signature {
        Signature {
            deletion_disposition: None,
            id: "test.owner.store".to_string(),
            name: "Owner Store".to_string(),
            category: Category::Developer,
            family: Default::default(),
            risk: RiskTier::Rebuild,
            strategy: CleanStrategy::OwnerProvider,
            paths: Vec::new(),
            exclusions: Vec::new(),
            description: "A store only its owner can enumerate.".to_string(),
            min_age_days: None,
            include_prefixes: Vec::new(),
            exclude_prefixes: Vec::new(),
            intensive_only: false,
            platforms: vec![PlatformKind::current()],
            discovery: Default::default(),
            unit: None,
            owner: "Cargo".to_string(),
            priority: 0,
            fail_if_running: vec!["cargo".to_string()],
            provider: "Cargo".to_string(),
            provider_id: Some("test.owner".to_string()),
            artifact_kind: Default::default(),
            consequence: String::new(),
        }
    }

    fn catalog(
        provider: Arc<dyn OwnerScopedProvider>,
    ) -> (SignatureRegistry, OwnerProviderRegistry) {
        let mut registry = SignatureRegistry::new();
        registry.register(catalog_signature());
        (registry, OwnerProviderRegistry::new(vec![provider]))
    }

    fn environment() -> PlatformEnvironment {
        PlatformEnvironment::simulated(PathFlavor::current())
    }

    fn discover(registry: &SignatureRegistry, providers: &OwnerProviderRegistry) -> Vec<ScanItem> {
        providers.scan_items(registry, Category::Developer, false, &[], &environment())
    }

    fn unit(key: &str, bytes: u64) -> OwnerUnitObservation {
        OwnerUnitObservation::ready(key, PathBuf::from("/store").join(key), bytes, bytes, 2)
    }

    /// A provider that stops the scan ends the owner pass: no provider after
    /// it in catalog order reports units, even one that already ran beside it
    /// (#493), and the scan states that it was cancelled. Which providers may
    /// still start once the stop is set is pinned by the lane tests in
    /// `scan_run`.
    #[test]
    fn stopping_one_owner_observation_reports_no_later_owner_units() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        struct StopSignal(Arc<AtomicBool>);
        impl crate::models::CancellationProbe for StopSignal {
            fn is_cancelled(&self) -> bool {
                self.0.load(Ordering::SeqCst)
            }
        }
        struct Observed {
            id: &'static str,
            stop: Arc<AtomicBool>,
            calls: Arc<AtomicUsize>,
            cancel_after_read: bool,
        }
        impl OwnerScopedProvider for Observed {
            fn id(&self) -> &'static str {
                self.id
            }
            fn platforms(&self) -> &'static [PlatformKind] {
                &[
                    PlatformKind::Macos,
                    PlatformKind::Windows,
                    PlatformKind::Linux,
                ]
            }
            fn consequence(&self) -> &'static str {
                "fixture only"
            }
            fn requires_confirmation(&self) -> bool {
                true
            }
            fn scan(
                &self,
                _: &PlatformEnvironment,
                _: &RunningProcessPolicy,
            ) -> OwnerStoreObservation {
                self.calls.fetch_add(1, Ordering::SeqCst);
                if self.cancel_after_read {
                    self.stop.store(true, Ordering::SeqCst);
                    return OwnerStoreObservation::ready(None, Vec::new());
                }
                OwnerStoreObservation::ready(
                    Some(PathBuf::from("/store")),
                    vec![OwnerUnitObservation::ready(
                        "later",
                        PathBuf::from("/store/later"),
                        4_096,
                        4_096,
                        1,
                    )],
                )
            }
            fn prepare(
                &self,
                _: &PlatformEnvironment,
                _: &RunningProcessPolicy,
                _: &[OwnerProviderSelection],
            ) -> Result<OwnerProviderAuthorization, OwnerProviderRefusal> {
                panic!("profiling cannot authorize cleanup")
            }
            fn execute(
                &self,
                _: &PlatformEnvironment,
                _: &OwnerProviderAuthorization,
            ) -> OwnerProviderExecution {
                panic!("profiling cannot execute cleanup")
            }
        }
        let stop = Arc::new(AtomicBool::new(false));
        let first_calls = Arc::new(AtomicUsize::new(0));
        let later_calls = Arc::new(AtomicUsize::new(0));
        let providers = OwnerProviderRegistry::new(vec![
            Arc::new(Observed {
                id: "test.first",
                stop: Arc::clone(&stop),
                calls: Arc::clone(&first_calls),
                cancel_after_read: true,
            }),
            Arc::new(Observed {
                id: "test.later",
                stop: Arc::clone(&stop),
                calls: Arc::clone(&later_calls),
                cancel_after_read: false,
            }),
        ]);
        let mut registry = SignatureRegistry::new();
        for (id, priority) in [("test.first", 2), ("test.later", 1)] {
            let mut entry = catalog_signature();
            entry.id = id.into();
            entry.provider_id = Some(id.into());
            entry.priority = priority;
            registry.register(entry);
        }
        let result = crate::scanner::ScanEngine::scan(
            &crate::scanner::ScanSources {
                registry: &registry,
                lifecycle_providers: &crate::cleaner::LifecycleProviderRegistry::new(Vec::new()),
                owner_providers: &providers,
                environment: &environment(),
            },
            &crate::models::ScanRequest {
                categories: Some(vec![Category::Developer]),
                excluded_signatures: Vec::new(),
                intensive_cleanup: false,
            },
            &StopSignal(stop),
            |_| {},
        );
        assert_eq!(first_calls.load(Ordering::SeqCst), 1);
        assert!(later_calls.load(Ordering::SeqCst) <= 1);
        assert!(result.cancelled);
        assert_eq!(result.quality, ObservationQuality::Partial);
        assert!(result
            .gaps
            .iter()
            .any(|gap| gap.kind == crate::models::ScanGapKind::Cancelled));
        assert_eq!(result.total_bytes, 0);
    }

    #[test]
    fn refused_provider_diagnostics_survive_projection_without_granting_authority() {
        for kind in [
            crate::models::ScanGapKind::ToolMissing,
            crate::models::ScanGapKind::UnsupportedAdapter,
        ] {
            let mut provider = StatedProvider::refusing(
                "test.owner",
                ProviderStatus::Blocked,
                "권한이 아닌 도구 문제",
            );
            provider.store.inspection_issue = Some(kind);
            let (registry, providers) = catalog(provider.shared());
            let items = discover(&registry, &providers);
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].inspection_issue, Some(kind));
            assert!(!items[0].is_selected);
            assert!(!items[0].allows_cleanup());
        }
        let provider = StatedProvider::refusing(
            "test.owner",
            ProviderStatus::Unsupported,
            "permission denied",
        );
        let (registry, providers) = catalog(provider.shared());
        assert_eq!(
            discover(&registry, &providers)[0].inspection_issue,
            Some(crate::models::ScanGapKind::UnsupportedAdapter)
        );
    }

    #[test]
    fn an_in_use_owner_unit_is_reviewable_and_never_selected() {
        let mut in_use = unit("active", 4096);
        in_use.state = OwnerUnitState::InUse;
        in_use.detail = Some("Close the owner first".into());
        let (registry, providers) =
            catalog(StatedProvider::enumerating("test.owner", vec![in_use]).shared());
        let items = discover(&registry, &providers);
        assert!(items[0].owner_running);
        assert!(!items[0].is_selected);
        assert_eq!(
            items[0].disposition.eligibility,
            crate::models::CleanupEligibility::Reviewable
        );
        assert_eq!(items[0].cleanable_bytes(), 4096);
        assert_eq!(items[0].quality, crate::models::ObservationQuality::Fresh);
    }

    /// Every enumerated unit becomes one item with its own identity and its own
    /// bytes, and none of them is pre-selected: a provider's units are removed
    /// only when the user says which.
    #[test]
    fn a_store_becomes_one_item_per_unit_and_none_is_pre_selected() {
        let (registry, providers) = catalog(
            StatedProvider::enumerating("test.owner", vec![unit("b", 4_096), unit("a", 2_048)])
                .shared(),
        );

        let items = discover(&registry, &providers);

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "test.owner.store.a", "units are sorted by key");
        assert_eq!(items[1].id, "test.owner.store.b");
        assert_eq!(items[0].size.observed_bytes(), 2_048);
        assert_eq!(items[0].file_count, 2);
        assert_eq!(items[0].unit.root, "/store");
        assert_eq!(
            std::path::Path::new(&items[0].unit.path),
            PathBuf::from("/store").join("a"),
            "the provider path uses the separators of the stated platform"
        );
        assert!(items.iter().all(|item| item.disposition.is_cleanable()));
        assert!(
            items.iter().all(|item| !item.is_selected),
            "a provider unit is offered for explicit selection, never pre-approved"
        );
    }

    /// An advisory unit stays visible with the bytes it occupies and is never
    /// cleanable, and a blocked unit stays visible with the provider's reason.
    #[test]
    fn advisory_and_blocked_units_stay_visible_with_their_bytes() {
        let (registry, providers) = catalog(
            StatedProvider::enumerating(
                "test.owner",
                vec![
                    OwnerUnitObservation::advisory(
                        "advised",
                        PathBuf::from("/store/advised"),
                        8_192,
                        16_384,
                        7,
                        "its owner decides",
                    ),
                    OwnerUnitObservation::blocked(
                        "blocked",
                        PathBuf::from("/store/blocked"),
                        1_024,
                        2_048,
                        1,
                        "an entry is not part of the store",
                    ),
                ],
            )
            .shared(),
        );

        let items = discover(&registry, &providers);

        assert_eq!(items.len(), 2);
        assert_eq!(
            items[0].disposition.eligibility,
            crate::models::CleanupEligibility::Advisory
        );
        assert!(!items[0].is_selected);
        assert_eq!(
            items[0].size.observed_bytes(),
            16_384,
            "an advisory unit keeps the bytes the measurement observed"
        );
        assert_eq!(
            items[1].disposition.eligibility,
            crate::models::CleanupEligibility::Blocked
        );
        assert_eq!(
            items[1].incomplete_reason.as_deref(),
            Some("an entry is not part of the store")
        );
        assert_eq!(
            items[1].size.observed_bytes(),
            2_048,
            "a refused unit keeps the bytes it was measured at"
        );
    }

    /// A store that could not be read is still inventoried, with the
    /// provider's own reason and no invented bytes.
    #[test]
    fn an_unreadable_store_is_reported_with_its_reason() {
        let (registry, providers) = catalog(
            StatedProvider::refusing(
                "test.owner",
                ProviderStatus::PrerequisiteNotMet,
                "cargo is running",
            )
            .shared(),
        );

        let items = discover(&registry, &providers);

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "test.owner.store");
        assert_eq!(items[0].size.observed_bytes(), 0);
        assert_eq!(
            items[0].disposition.eligibility,
            crate::models::CleanupEligibility::Blocked
        );
        assert_eq!(
            items[0].incomplete_reason.as_deref(),
            Some("cargo is running")
        );
    }

    /// A catalog entry naming a provider this build does not implement offers
    /// nothing, and an id nothing implements cannot execute.
    #[test]
    fn an_unimplemented_provider_offers_nothing_and_cannot_execute() {
        let (registry, providers) =
            catalog(StatedProvider::enumerating("test.other", vec![]).shared());
        assert!(discover(&registry, &providers).is_empty());

        let outcome = providers.execute(
            &OwnerProviderAuthorization {
                deletion_disposition:
                    neati_core::domain::cleanup::DeletionDisposition::PermanentDelete,
                signature_id: "test.owner.store".to_string(),
                provider_id: "test.owner".to_string(),
                risk: RiskTier::Rebuild,
                units: vec![plan_unit(
                    "test.owner.store.a",
                    "unit a",
                    std::path::Path::new("/store"),
                    &unit("a", 2_048),
                    neati_core::domain::identity::CleanupIdentity::new(
                        neati_core::domain::identity::FileIdentity::new(0, 0),
                        true,
                        0,
                        neati_core::domain::identity::ModifiedStamp::new(0, 0),
                    ),
                )],
                refusals: Vec::new(),
                process_guard: RunningProcessPolicy::none(),
                requires_confirmation: true,
            },
            &environment(),
        );
        assert_eq!(outcome.units.len(), 1);
        assert_eq!(outcome.units[0].status, ProviderStatus::Unsupported);
        assert_eq!(outcome.reclaimed_bytes(), 0);
    }

    /// The authorization a plan carries is stamped from the catalog rather than
    /// from the provider's own answer, so a plan cannot claim a risk tier or a
    /// process guard the catalog does not state.
    #[test]
    fn preparing_stamps_the_catalog_facts_onto_the_authorization() {
        let (registry, providers) =
            catalog(StatedProvider::enumerating("test.owner", vec![]).shared());

        let prepared = providers
            .prepare(
                &registry,
                "test.owner.store",
                &[OwnerProviderSelection {
                    item_id: "test.owner.store.a".to_string(),
                    name: "unit a".to_string(),
                    path: PathBuf::from("/store/a"),
                    expected_bytes: 2_048,
                }],
                &environment(),
            )
            .expect("a registered provider prepares");

        assert_eq!(prepared.signature_id, "test.owner.store");
        assert_eq!(prepared.provider_id, "test.owner");
        assert_eq!(prepared.risk, RiskTier::Rebuild);
        assert_eq!(
            prepared.process_guard.executables(),
            &["cargo".to_string()],
            "the guard comes from the catalog entry"
        );
        assert!(prepared.requires_confirmation);
    }

    /// A provider's own refusal is refused as a value, not converted into
    /// another operation or another provider.
    #[test]
    fn a_provider_refusal_is_returned_as_its_own_value() {
        let mut provider = StatedProvider::enumerating("test.owner", vec![]);
        provider.refusal = Some(OwnerProviderRefusal::new(
            ProviderStatus::Unsupported,
            "this store has no adapter here",
        ));
        let (registry, providers) = catalog(provider.shared());

        let refusal = providers
            .prepare(&registry, "test.owner.store", &[], &environment())
            .expect_err("the provider refused");
        assert_eq!(refusal.status, ProviderStatus::Unsupported);
        assert_eq!(refusal.detail, "this store has no adapter here");
    }

    /// The execution path returns the provider's per-unit outcomes unchanged:
    /// the registry adds no success of its own.
    #[test]
    fn execution_returns_the_providers_own_outcomes() {
        let mut provider = StatedProvider::enumerating("test.owner", vec![]);
        provider.executed = OwnerProviderExecution {
            units: vec![OwnerUnitOutcome::cleaned("test.owner.store.a", "a", 4_096)],
        };
        let (_, providers) = catalog(provider.shared());

        let outcome = providers.execute(
            &OwnerProviderAuthorization {
                deletion_disposition:
                    neati_core::domain::cleanup::DeletionDisposition::PermanentDelete,
                signature_id: "test.owner.store".to_string(),
                provider_id: "test.owner".to_string(),
                risk: RiskTier::Rebuild,
                units: Vec::new(),
                refusals: Vec::new(),
                process_guard: RunningProcessPolicy::none(),
                requires_confirmation: true,
            },
            &environment(),
        );

        assert_eq!(outcome.reclaimed_bytes(), 4_096);
    }

    #[test]
    fn changed_owner_mutation_channel_is_refused_before_execution() {
        let mut provider = StatedProvider::enumerating("test.owner", vec![]);
        provider.executed = OwnerProviderExecution {
            units: vec![OwnerUnitOutcome::cleaned("item", "a", 4096)],
        };
        let (registry, providers) = catalog(provider.shared());
        let mut prepared = providers
            .prepare(&registry, "test.owner.store", &[], &environment())
            .unwrap();
        prepared.units.push(plan_unit(
            "item",
            "unit",
            std::path::Path::new("/store"),
            &unit("a", 4096),
            neati_core::domain::identity::CleanupIdentity::new(
                neati_core::domain::identity::FileIdentity::new(0, 0),
                true,
                0,
                neati_core::domain::identity::ModifiedStamp::new(0, 0),
            ),
        ));
        prepared.deletion_disposition = neati_core::domain::cleanup::DeletionDisposition::Trash;
        let outcome = providers.execute(&prepared, &environment());
        assert_eq!(outcome.units.len(), 1);
        assert_eq!(outcome.units[0].status, ProviderStatus::Blocked);
        assert_eq!(outcome.reclaimed_bytes(), 0);
        assert_eq!(outcome.units[0].moved_to_trash_bytes, 0);
    }
}
