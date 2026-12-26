use super::observation::{ScanLimits, TraversalCounters, WalkContext};
use crate::applications::RunningApplications;
use crate::cache_providers::{CacheProviderRegistry, CacheProviderScanner};
use crate::cleaner::LifecycleProviderRegistry;
use crate::docker::DockerAdapter;
use crate::execution_budget::shared_scan_pool;
use crate::models::{
    resolve_unit_overlaps_indexed, CancellationProbe, Category, CategoryResult, EligibilitySummary,
    ObservationQuality, PathIdentity, RiskTier, ScanEvent, ScanGap, ScanGapKind, ScanItem,
    ScanResult, UnitRelationship,
};
use crate::orbstack::OrbStackAdapter;
use crate::scanner::DirectoryScanner;
use crate::signatures::SignatureRegistry;
use neati_core::domain::scan::ScanSpan;
use neati_core::domain::ScanMetrics;
use neati_platform::PlatformEnvironment;
use std::cell::RefCell;
use std::path::Path;
use std::time::{Instant, SystemTime};
use uuid::Uuid;

use crate::scanner::relationship::{ScanAnchors, ScanRelationships};

mod lanes;
use lanes::ScanEvents;

pub struct ScanEngine;

fn route_exact_owner_observations(
    categories: &mut [CategoryResult],
    registry: &SignatureRegistry,
    relationships: &RefCell<ScanRelationships>,
) {
    neati_core::domain::scan::overlap::route_exact_observations_to_owners_with(
        categories,
        |observation, owner| {
            let (Some(observation_signature), Some(owner_signature)) = (
                registry.get(&observation.signature_id),
                registry.get(&owner.signature_id),
            ) else {
                return false;
            };
            observation_signature.strategy == crate::models::CleanStrategy::Manual
                && observation_signature.provider_id.is_none()
                && owner_signature.strategy == crate::models::CleanStrategy::OwnerProvider
                && owner_signature
                    .provider_id
                    .as_ref()
                    .is_some_and(|id| !id.is_empty())
                && crate::safety::ToctouGuard::capture(Path::new(&observation.unit.path))
                    .zip(crate::safety::ToctouGuard::capture(Path::new(
                        &owner.unit.path,
                    )))
                    .is_some_and(|(left, right)| {
                        !left.entity().is_unknown() && left.entity().same_entity(right.entity())
                    })
                && relationships.borrow_mut().relationship(observation, owner)
                    == UnitRelationship::Equivalent
        },
    );
}

/// Routes exact owner observations and folds overlapping units, with one
/// relationship snapshot for the whole pass.
///
/// The fold asks only the retained units a candidate shares a path or an
/// identity with (#493); every other retained unit is one the relationship
/// would call distinct, so the verdicts are those of asking every unit.
fn resolve_scan_overlaps(
    categories: &mut [CategoryResult],
    registry: &SignatureRegistry,
) -> neati_core::domain::scan::OverlapReport {
    let relationships = RefCell::new(ScanRelationships::default());
    route_exact_owner_observations(categories, registry, &relationships);
    resolve_unit_overlaps_indexed(
        categories,
        &[],
        PathIdentity::CaseSensitive,
        |candidate, container| {
            scan_unit_relationship(candidate, container, registry, &relationships)
        },
        &ScanAnchors(&relationships),
    )
}

/// The relationship two units have, together with the cleanup policy the scan
/// can act on.
///
/// The structural answer shares `unit_relationship`'s algorithm with the
/// planner. Only this observation pass memoizes filesystem reads; planning
/// always inspects the current filesystem.
fn scan_unit_relationship(
    candidate: &ScanItem,
    container: &ScanItem,
    registry: &SignatureRegistry,
    relationships: &RefCell<ScanRelationships>,
) -> Option<UnitRelationship> {
    match relationships
        .borrow_mut()
        .relationship(candidate, container)
    {
        UnitRelationship::Equivalent
            if candidate.signature_id.starts_with(super::coverage::PREFIX)
                != container.signature_id.starts_with(super::coverage::PREFIX) =>
        {
            Some(UnitRelationship::SharedStorage)
        }
        UnitRelationship::Equivalent => Some(
            if exact_authorities_can_fold(candidate, container, registry) {
                UnitRelationship::Equivalent
            } else {
                // One location through two rules that disagree about what may be
                // done with it: the bytes are counted once and neither rule's
                // operation decides for the other.
                UnitRelationship::EquivalentConflict
            },
        ),
        UnitRelationship::Contained => {
            if containment_policies_are_compatible(candidate, container, registry) {
                Some(UnitRelationship::Contained)
            } else {
                Some(UnitRelationship::AuthorityConflict)
            }
        }
        other => Some(other),
    }
}

fn exact_authorities_can_fold(
    left: &ScanItem,
    right: &ScanItem,
    registry: &SignatureRegistry,
) -> bool {
    if left.signature_id == right.signature_id {
        return true;
    }
    if left.risk == RiskTier::Manual || right.risk == RiskTier::Manual {
        return true;
    }
    let left_specialized = !left.unit.kind.is_filesystem();
    let right_specialized = !right.unit.kind.is_filesystem();
    if left_specialized != right_specialized {
        return true;
    }
    if left_specialized {
        return false;
    }
    containment_policies_are_compatible(left, right, registry)
}

fn containment_policies_are_compatible(
    nested: &ScanItem,
    container: &ScanItem,
    registry: &SignatureRegistry,
) -> bool {
    // A rule whose scope is switched off states nothing about what may be done
    // here: it is discovered for visibility, so it cannot constrain a rule the
    // current settings do run.
    if !nested.gate.is_open() || !container.gate.is_open() {
        return true;
    }
    if !nested.unit.kind.is_filesystem()
        || !container.unit.kind.is_filesystem()
        || nested.risk == RiskTier::Manual
        || container.risk == RiskTier::Manual
    {
        return false;
    }
    if nested.signature_id == container.signature_id {
        return true;
    }
    let (Some(nested_signature), Some(container_signature)) = (
        registry.get(&nested.signature_id),
        registry.get(&container.signature_id),
    ) else {
        return false;
    };
    nested_signature.strategy == container_signature.strategy
        && nested_signature.min_age_days == container_signature.min_age_days
        && same_string_set(
            &nested_signature.exclusions,
            &container_signature.exclusions,
        )
        && same_string_set(
            &nested_signature.fail_if_running,
            &container_signature.fail_if_running,
        )
        && nested_signature.ownership() == container_signature.ownership()
}

fn same_string_set(left: &[String], right: &[String]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut left = left.iter().map(String::as_str).collect::<Vec<_>>();
    let mut right = right.iter().map(String::as_str).collect::<Vec<_>>();
    left.sort_unstable();
    right.sort_unstable();
    left == right
}

fn aggregate_quality(
    qualities: impl IntoIterator<Item = ObservationQuality>,
) -> ObservationQuality {
    let mut saw_any = false;
    let mut all_fresh = true;
    let mut all_unavailable = true;
    for quality in qualities {
        saw_any = true;
        all_fresh &= quality == ObservationQuality::Fresh;
        all_unavailable &= quality == ObservationQuality::Unavailable;
    }
    if !saw_any || all_fresh {
        ObservationQuality::Fresh
    } else if all_unavailable {
        ObservationQuality::Unavailable
    } else {
        ObservationQuality::Partial
    }
}

fn add_scan_gap(gaps: &mut Vec<ScanGap>, kind: ScanGapKind, count: u64) {
    if count == 0 {
        return;
    }
    if let Some(existing) = gaps.iter_mut().find(|gap| gap.kind == kind) {
        existing.count = existing.count.saturating_add(count);
    } else {
        gaps.push(ScanGap { kind, count });
    }
}

/// Reports the source's typed diagnostic. Legacy observations stay unknown;
/// prose and the location alone cannot prove a remediation.
pub fn scan_gap_kind(item: &ScanItem) -> Option<ScanGapKind> {
    (item.quality != ObservationQuality::Fresh)
        .then_some(item.inspection_issue.unwrap_or(ScanGapKind::Unknown))
}

/// What a category's log says about locations it could not fully read: one line
/// per kind of gap, with a count and one example.
///
/// Every location is still reported by its own row and by the scan's
/// `incomplete_reasons`. One line each filled the log's 1 MB within a few scans
/// on a Mac without Full Disk Access, and pushed real failures out (#571).
fn inspection_gap_lines(category: Category, items: &[ScanItem]) -> Vec<String> {
    let mut groups: Vec<(ScanGapKind, usize, &ScanItem)> = Vec::new();
    for item in items {
        if item.quality == ObservationQuality::Fresh && item.incomplete_reason.is_none() {
            continue;
        }
        let kind = item.inspection_issue.unwrap_or(ScanGapKind::Unknown);
        match groups.iter_mut().find(|(known, ..)| *known == kind) {
            Some((_, count, _)) => *count += 1,
            None => groups.push((kind, 1, item)),
        }
    }
    groups
        .into_iter()
        .map(|(kind, count, example)| {
            format!(
                "Could not fully inspect {count} {} location(s) ({kind:?}); for example {}: {}",
                category.display_name(),
                example.name,
                example
                    .incomplete_reason
                    .as_deref()
                    .or(example.disposition.reason.as_deref())
                    .unwrap_or("Inaccessible")
            )
        })
        .collect()
}

fn apply_verified_cache_owner_state(item: &mut ScanItem, running: Option<bool>) {
    match running {
        Some(true) => item.owner_running = true,
        Some(false) => {}
        None => {
            item.quality = ObservationQuality::Unavailable;
            item.incomplete_reason = Some("Owner process state could not be verified".into());
            item.inspection_issue = Some(ScanGapKind::OwnerStateUnknown);
        }
    }
    item.disposition = item.derive_disposition();
    item.is_selected = item.is_pre_selectable();
}

pub(crate) fn apply_signature_owner_state(
    items: &mut [ScanItem],
    signature: &crate::models::Signature,
    processes: &dyn neati_core::domain::cleanup::RunningProcessProbe,
) {
    let guard = signature.process_guard();
    if !guard.is_empty() {
        let running = processes.running(&guard).map(|names| !names.is_empty());
        for item in items {
            apply_verified_cache_owner_state(item, running);
        }
    }
}

/// The item as the scan reports it, or nothing when it is absent or a complete
/// observation of an empty path: neither carries anything a user could act on.
fn retained(item: ScanItem) -> Option<ScanItem> {
    let item = item.with_derived_disposition();
    let is_empty_fresh = item.quality == ObservationQuality::Fresh && item.observed_bytes() == 0;
    (item.exists && !is_empty_fresh).then_some(item)
}

/// The retained items and byte populations of one category.
///
/// `total_bytes` is the observed footprint, including blocked/advisory rows;
/// `cleanable_bytes` and the Safe/Rebuild buckets include only eligible bytes.
struct CategoryAccumulator {
    items: Vec<ScanItem>,
    total_bytes: u64,
    cleanable_bytes: u64,
    safe_bytes: u64,
    rebuild_bytes: u64,
    manual_bytes: u64,
    eligibility: EligibilitySummary,
    suppressed_duplicate_count: u64,
    suppressed_duplicate_bytes: u64,
}

impl Default for CategoryAccumulator {
    fn default() -> Self {
        Self::new()
    }
}

impl CategoryAccumulator {
    fn new() -> Self {
        Self {
            items: Vec::new(),
            total_bytes: 0,
            cleanable_bytes: 0,
            safe_bytes: 0,
            rebuild_bytes: 0,
            manual_bytes: 0,
            eligibility: EligibilitySummary::default(),
            suppressed_duplicate_count: 0,
            suppressed_duplicate_bytes: 0,
        }
    }

    /// Accounts one item, unless it is not worth retaining.
    ///
    /// Duplicate and containment decisions require the complete scan: stable
    /// filesystem identity, authority compatibility, and observation coverage
    /// can all cross category boundaries. This accumulator therefore retains
    /// every actionable discovery; the resolver makes the deterministic fold
    /// after every category has finished.
    fn push(&mut self, item: ScanItem) {
        let Some(item) = retained(item) else {
            return;
        };
        let bytes = item.cleanable_bytes();
        let observed = item.observed_bytes();
        self.total_bytes += observed;
        self.cleanable_bytes += bytes;
        self.eligibility.add(&item);
        if item.disposition.eligibility.is_cleanable() {
            match item.risk {
                RiskTier::Safe => self.safe_bytes += bytes,
                RiskTier::Rebuild => self.rebuild_bytes += bytes,
                RiskTier::Manual => {}
            }
        } else if item.risk == RiskTier::Manual {
            self.manual_bytes += observed;
        }
        self.items.push(item);
    }

    fn finalize(
        mut self,
        category: Category,
        forced_quality: Option<ObservationQuality>,
    ) -> CategoryResult {
        self.items.sort_by(|left, right| {
            right
                .size
                .observed_bytes()
                .cmp(&left.size.observed_bytes())
                .then_with(|| left.name.cmp(&right.name))
        });

        let quality = forced_quality
            .unwrap_or_else(|| aggregate_quality(self.items.iter().map(|item| item.quality)));
        let skipped_entry_count = self.items.iter().map(|item| item.skipped_entry_count).sum();
        let incomplete_item_count = self
            .items
            .iter()
            .filter(|item| item.quality != ObservationQuality::Fresh)
            .count() as u64;
        for line in inspection_gap_lines(category, &self.items) {
            crate::diagnostics::log_error("scanner", &line);
        }

        CategoryResult {
            category,
            display_name: category.display_name().to_string(),
            items: self.items,
            total_bytes: self.total_bytes,
            cleanable_bytes: self.cleanable_bytes,
            safe_bytes: self.safe_bytes,
            rebuild_bytes: self.rebuild_bytes,
            manual_bytes: self.manual_bytes,
            quality,
            skipped_entry_count,
            incomplete_item_count,
            eligibility: self.eligibility,
            suppressed_duplicate_count: self.suppressed_duplicate_count,
            suppressed_duplicate_bytes: self.suppressed_duplicate_bytes,
            // Filled by `resolve_unit_overlaps`, which is the only place that
            // can see the whole result: a unit is overlapped by one in another
            // category as readily as by one beside it.
            suppressed_overlap_count: 0,
            suppressed_overlap_bytes: 0,
            ambiguous_overlap_count: 0,
            ambiguous_overlap_bytes: 0,
        }
    }
}

impl ScanEngine {
    /// Executes a full or filtered scan across all categories, emitting streaming events.
    ///
    /// The environment is threaded explicitly: signature paths, size
    /// exclusions, and external provider caches all resolve through it, so a
    /// scan cannot silently fall back to the running process's own profile.
    /// Lifecycle providers are threaded the same way: which providers exist is
    /// decided by the caller that owns them, not by the scan.
    /// The request's own facts are passed explicitly rather than bundled: each
    /// one is a decision the caller owns, and a struct would only move the same
    /// list one call site away.
    #[allow(clippy::too_many_arguments)]
    pub fn scan<F>(
        registry: &SignatureRegistry,
        lifecycle_providers: &LifecycleProviderRegistry,
        owner_providers: &crate::cleaner::OwnerProviderRegistry,
        categories_filter: Option<&[Category]>,
        excluded_signatures: &[String],
        intensive_cleanup: bool,
        environment: &PlatformEnvironment,
        cancellation: &dyn crate::models::CancellationProbe,
        on_event: F,
    ) -> ScanResult
    where
        F: FnMut(ScanEvent) + Send,
    {
        Self::scan_observing(
            registry,
            lifecycle_providers,
            owner_providers,
            categories_filter,
            excluded_signatures,
            intensive_cleanup,
            environment,
            cancellation,
            &RunningApplications::probe,
            on_event,
        )
    }

    /// [`Self::scan`] with a stated process table instead of this machine's.
    /// Tests use it so that an open application cannot change their result
    /// (#563); it scans the same way and authorizes nothing.
    #[allow(clippy::too_many_arguments)]
    pub fn scan_observing<F>(
        registry: &SignatureRegistry,
        lifecycle_providers: &LifecycleProviderRegistry,
        owner_providers: &crate::cleaner::OwnerProviderRegistry,
        categories_filter: Option<&[Category]>,
        excluded_signatures: &[String],
        intensive_cleanup: bool,
        environment: &PlatformEnvironment,
        cancellation: &dyn crate::models::CancellationProbe,
        observe_applications: &dyn Fn() -> RunningApplications,
        on_event: F,
    ) -> ScanResult
    where
        F: FnMut(ScanEvent) + Send,
    {
        Self::scan_with_cache_providers(
            registry,
            lifecycle_providers,
            owner_providers,
            categories_filter,
            excluded_signatures,
            intensive_cleanup,
            environment,
            cancellation,
            &CacheProviderRegistry,
            observe_applications,
            on_event,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn scan_with_cache_providers<F>(
        registry: &SignatureRegistry,
        lifecycle_providers: &LifecycleProviderRegistry,
        owner_providers: &crate::cleaner::OwnerProviderRegistry,
        categories_filter: Option<&[Category]>,
        excluded_signatures: &[String],
        intensive_cleanup: bool,
        environment: &PlatformEnvironment,
        cancellation: &dyn crate::models::CancellationProbe,
        cache_providers: &dyn CacheProviderScanner,
        observe_applications: &dyn Fn() -> RunningApplications,
        mut on_event: F,
    ) -> ScanResult
    where
        F: FnMut(ScanEvent) + Send,
    {
        let scan_id = Uuid::new_v4().to_string();
        let started_at = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let started = std::time::Instant::now();
        // Every lane reports through one ordered channel.
        let events = ScanEvents::new(&mut on_event);

        events.send(ScanEvent::Started {
            scan_id: scan_id.clone(),
        });

        let target_categories = categories_filter.unwrap_or(&[
            Category::Ai,
            Category::Developer,
            Category::Container,
            Category::System,
        ]);

        let mut category_results = Vec::new();
        let mut total_bytes = 0u64;
        let mut cleanable_bytes = 0u64;
        let mut safe_bytes = 0u64;
        let mut rebuild_bytes = 0u64;
        let mut manual_bytes = 0u64;
        let mut skipped_entry_count = 0u64;
        let mut incomplete_item_count = 0u64;
        // Traversals that stopped before covering every root they name. A
        // cancellation is the only reason one stops today, and the scan states
        // both facts: the typed gap says the scan was stopped, and this says
        // which coverage it therefore does not have.
        let mut scanned_incomplete_selectors = 0u64;
        let mut eligibility = EligibilitySummary::default();
        let mut suppressed_duplicate_count = 0u64;
        let mut suppressed_duplicate_bytes = 0u64;
        let mut gaps = Vec::new();
        let mut spans = Vec::new();
        let mut provider_incomplete_reasons = Vec::new();
        let mut provider_scan_incomplete = false;
        // One process-table pass for the whole scan: the scan asks which
        // application bundles are running, and every signature sees the same
        // answer.
        let process_started = Instant::now();
        let running_apps = observe_applications();
        spans.push(span("scan.process_snapshot", process_started));
        // Reuse the explicitly bounded shared scan pool (see
        // `execution_budget`); never expand pools per request.
        let pool_started = Instant::now();
        let directory_pool = shared_scan_pool();
        spans.push(span("scan.pool_startup", pool_started));
        // The scan's own bounds and counters. The limits are stated once, and
        // the counters are what turn them into a measurement: the peak
        // outstanding directory-task count is checked against the bound by the
        // tests and reported to the interface.
        let limits = ScanLimits::default();
        let counters = TraversalCounters::default();
        // A root two rules name with the same measurement parameters is walked
        // once per scan (#493), unless both rules reach it at the same moment;
        // the memo is dropped with the scan.
        let measurements = super::measurement_memo::MeasurementMemo::default();
        // Extra AI tool profiles: observation-only entries with unregistered
        // ids, snapshotted so this scan sees one consistent profile list.
        let profile_overlay = registry.profile_overlay();

        let mut steps = Vec::new();
        for &category in target_categories {
            // Discovery and eligibility are decided separately: the registry
            // returns what this scope looks at, and the gate states what the
            // scope permits for each unit that is found.
            let profiles = profile_overlay.iter().filter(|signature| {
                signature.category == category && signature.supports_current_platform()
            });
            steps.extend(
                registry
                    .by_category_for_mode(category, intensive_cleanup)
                    .into_iter()
                    .chain(profiles)
                    .filter(|signature| !excluded_signatures.contains(&signature.id))
                    .map(|signature| (category, StepKind::Signature(signature))),
            );
            if category == Category::Developer {
                steps.push((category, StepKind::PackageCaches));
            }
            steps.push((category, StepKind::LifecycleProviders));
            steps.push((category, StepKind::OwnerProviders));
            if category == Category::Container {
                steps.push((category, StepKind::Containers));
            }
        }
        // The steps that wait for another program begin first, so their wait
        // overlaps with the walks instead of following them.
        let (waiting, walking): (Vec<usize>, Vec<usize>) =
            (0..steps.len()).partition(|&index| !matches!(steps[index].1, StepKind::Signature(_)));
        let start_order = [waiting, walking].concat();
        let announced = target_categories
            .iter()
            .map(|_| std::sync::Once::new())
            .collect::<Vec<_>>();

        let run_step = |index: usize, (category, kind): &(Category, StepKind<'_>)| {
            if let Some(position) = target_categories.iter().position(|c| c == category) {
                announced[position].call_once(|| {
                    events.send(ScanEvent::CategoryStarted {
                        category: *category,
                    });
                });
            }
            let progress = lanes::StepProgress {
                index,
                events: &events,
            };
            let started = Instant::now();
            let mut outcome = StepOutcome::default();
            match kind {
                // Filesystem signatures.
                StepKind::Signature(signature) => {
                    let context =
                        WalkContext::new(environment, cancellation, limits, &counters, &progress)
                            .for_structured_state_policy(signature.structured_state_policy())
                            .with_measurement_memo(&measurements);
                    let mut scanned = DirectoryScanner::scan_signature_with_context(
                        signature,
                        directory_pool,
                        &context,
                        signature.eligibility_gate(intensive_cleanup),
                        &running_apps,
                    );
                    let use_started = Instant::now();
                    apply_signature_owner_state(&mut scanned.items, signature, &running_apps);
                    outcome.spans.push(span(
                        format!("{}.owner_state_projection", signature.id),
                        use_started,
                    ));
                    outcome.spans.push(span(signature.id.clone(), started));
                    outcome.spans.extend(scanned.spans);
                    outcome.selector_incomplete = scanned.selector_incomplete;
                    outcome.keep(scanned.items, &events, &crate::models::NeverCancelled);
                }
                // Tool-owned package caches apply the request contract before
                // discovery and report command/measurement coverage explicitly.
                StepKind::PackageCaches => {
                    let scanned = cache_providers.scan_items(
                        registry,
                        excluded_signatures,
                        environment,
                        cancellation,
                        limits,
                        &counters,
                        &progress,
                    );
                    outcome.spans.push(span("cache_providers", started));
                    outcome.spans.extend(scanned.spans);
                    outcome.failures = scanned.failures;
                    outcome.stopped = scanned.cancelled;
                    outcome.keep(scanned.items, &events, &crate::models::NeverCancelled);
                }
                // Lifecycle providers own stores no path-shaped rule may touch.
                // Their candidates are discovered here — in the category their
                // catalog entry declares — and are never auto-selected.
                StepKind::LifecycleProviders => {
                    let items = lifecycle_providers.scan_items(
                        registry,
                        *category,
                        intensive_cleanup,
                        excluded_signatures,
                        environment,
                    );
                    outcome.spans.push(span(
                        format!("lifecycle_providers.{category:?}").to_lowercase(),
                        started,
                    ));
                    outcome.keep(items, &events, cancellation);
                }
                // Owner-scoped providers enumerate the units of a store whose
                // semantics only its owner knows. Every one of them is offered
                // for explicit selection. They read the scan's own process
                // snapshot and open-file verdicts, run side by side on the
                // shared pool, and name the store they are reading while they
                // read it (#493).
                StepKind::OwnerProviders => {
                    let items = owner_providers.scan_items_in(
                        registry,
                        *category,
                        intensive_cleanup,
                        excluded_signatures,
                        environment,
                        &crate::cleaner::OwnerScan::of_scan(
                            &running_apps,
                            cancellation,
                            directory_pool,
                        ),
                        &mut outcome.spans,
                        &progress,
                    );
                    outcome.keep(items, &events, cancellation);
                }
                // Typed container adapters report cleanable or
                // observation-only storage.
                StepKind::Containers => {
                    let items = DockerAdapter::scan_items(environment)
                        .into_iter()
                        .chain(OrbStackAdapter::scan_items(environment))
                        .collect();
                    outcome.spans.push(span("containers", started));
                    outcome.keep(items, &events, cancellation);
                }
            }
            outcome.stopped |= cancellation.is_cancelled();
            events.step_finished(index);
            outcome
        };
        let outcomes = lanes::run_steps(
            &steps,
            &start_order,
            lanes::SCAN_LANES,
            cancellation,
            &run_step,
        );

        // Everything below reads the outcomes in catalog order.
        let was_cancelled = cancellation.is_cancelled()
            || outcomes
                .iter()
                .any(|outcome| outcome.as_ref().is_none_or(|outcome| outcome.stopped));
        let mut outcomes = steps.iter().zip(outcomes).peekable();
        // A stopped scan reports the categories it reached, and finishes only
        // those whose every step ended before the stop.
        let mut finished_categories = Vec::new();
        for &category in target_categories {
            let mut accumulator = CategoryAccumulator::new();
            let mut reached = false;
            let mut finished = true;
            let mut incomplete = false;
            while let Some((_, outcome)) = outcomes.next_if(|((of, _), _)| *of == category) {
                let Some(outcome) = outcome else {
                    finished = false;
                    continue;
                };
                reached = true;
                finished &= !outcome.stopped;
                spans.extend(outcome.spans);
                scanned_incomplete_selectors += u64::from(outcome.selector_incomplete);
                for failure in outcome.failures {
                    incomplete = true;
                    provider_scan_incomplete = true;
                    add_scan_gap(&mut gaps, failure.kind, 1);
                    if !provider_incomplete_reasons.contains(&failure.reason) {
                        provider_incomplete_reasons.push(failure.reason);
                    }
                }
                for item in outcome.items {
                    accumulator.push(item);
                }
            }
            if !reached {
                continue;
            }
            if finished {
                finished_categories.push(category);
            }
            category_results.push(accumulator.finalize(
                category,
                (!finished || incomplete).then_some(ObservationQuality::Partial),
            ));
        }

        // Counting a location once is a decision about the whole result: a unit
        // inside a broader one is that unit's provenance, not a second total,
        // and the broader unit can be in another category. The categories are
        // restated before any number derived from them is reported.
        let overlap_started = Instant::now();
        super::coverage::route_to_owners(&mut category_results);
        let overlap = resolve_scan_overlaps(&mut category_results, registry);
        spans.push(ScanSpan {
            source_id: "scan.overlap_resolution".into(),
            duration_ms: overlap_started
                .elapsed()
                .as_millis()
                .min(u128::from(u64::MAX)) as u64,
        });
        let physical_started = Instant::now();
        let physical = super::shared_storage::audit(&mut category_results, environment);
        spans.push(ScanSpan {
            source_id: "scan.physical_overlap_audit".into(),
            duration_ms: physical_started
                .elapsed()
                .as_millis()
                .min(u128::from(u64::MAX)) as u64,
        });
        for category_result in &category_results {
            total_bytes += category_result.total_bytes;
            cleanable_bytes += category_result.cleanable_bytes;
            safe_bytes += category_result.safe_bytes;
            rebuild_bytes += category_result.rebuild_bytes;
            manual_bytes += category_result.manual_bytes;
            skipped_entry_count += category_result.skipped_entry_count;
            incomplete_item_count += category_result.incomplete_item_count;
            eligibility.merge(&category_result.eligibility);
            suppressed_duplicate_count += category_result.suppressed_duplicate_count;
            suppressed_duplicate_bytes += category_result.suppressed_duplicate_bytes;
        }
        let suppressed_overlap_count = overlap.suppressed_count;
        let suppressed_overlap_bytes = overlap.suppressed_bytes;
        let ambiguous_overlap_count = overlap.ambiguous_count + physical.count;
        let ambiguous_overlap_bytes = overlap.ambiguous_bytes.saturating_add(physical.bytes);

        // The per-category events carry the totals the resolution settled: a
        // category that folded an overlapping unit away reports what it now
        // accounts for, not what it held mid-scan.
        for category_result in &category_results {
            if !finished_categories.contains(&category_result.category) {
                continue;
            }
            events.send(ScanEvent::CategoryFinished {
                category: category_result.category,
                bytes: category_result.total_bytes,
                item_count: category_result.items.len(),
            });
        }

        let finished_at = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let mut incomplete_reasons = provider_incomplete_reasons;
        if physical.incomplete {
            incomplete_reasons.push(
                "Physical storage overlap could not be fully inspected; observed bytes are a range"
                    .into(),
            );
        }
        for cat in &category_results {
            for item in &cat.items {
                if let Some(reason) = &item.incomplete_reason {
                    if !incomplete_reasons.contains(reason) {
                        incomplete_reasons.push(reason.clone());
                    }
                }
                if let Some(kind) = scan_gap_kind(item) {
                    add_scan_gap(&mut gaps, kind, 1);
                }
            }
        }
        if was_cancelled {
            incomplete_reasons.push("Scan was cancelled before completion".to_string());
            add_scan_gap(&mut gaps, ScanGapKind::Cancelled, 1);
        }
        let has_selector_truncation = scanned_incomplete_selectors > 0;
        if has_selector_truncation {
            incomplete_reasons.push(
                "A pattern's traversal stopped before it covered every root it names".to_string(),
            );
        }
        // Item-derived gaps already contribute their own observation quality,
        // including the all-unavailable case. Only scan-level incompleteness
        // that is not represented by a retained item must force Partial.
        let scan_quality = if was_cancelled
            || has_selector_truncation
            || provider_scan_incomplete
            || physical.incomplete
        {
            ObservationQuality::Partial
        } else {
            aggregate_quality(category_results.iter().map(|cat| cat.quality))
        };

        let result = ScanResult {
            scan_id,
            valid_for_seconds: ScanResult::VALID_FOR_SECONDS,
            started_at,
            finished_at,
            categories: category_results,
            total_bytes,
            cleanable_bytes,
            safe_bytes,
            rebuild_bytes,
            manual_bytes,
            quality: scan_quality,
            incomplete_reasons,
            gaps,
            spans,
            skipped_entry_count,
            incomplete_item_count,
            eligibility,
            suppressed_duplicate_count,
            suppressed_duplicate_bytes,
            suppressed_overlap_count,
            suppressed_overlap_bytes,
            ambiguous_overlap_count,
            ambiguous_overlap_bytes,
            cancelled: was_cancelled,
            metrics: ScanMetrics {
                duration_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
                visited_entries: counters.visited_entries(),
                directories_read: counters.directories_read(),
                peak_outstanding_directory_tasks: counters.peak_outstanding_directory_tasks(),
            },
        };

        events.send(ScanEvent::Finished {
            result: result.clone(),
        });

        result
    }

    /// Rebuilds one authoritative snapshot from completed scan slices.
    ///
    /// Slices are never added as byte deltas. Their retained rows are combined
    /// first and the normal cross-category overlap and aggregate rules are run
    /// again, so a later category can still suppress or conflict with an
    /// earlier observation.
    pub fn merge_slices(
        registry: &SignatureRegistry,
        environment: &PlatformEnvironment,
        slices: &[ScanResult],
    ) -> Option<ScanResult> {
        let latest = slices.last()?.clone();
        let mut categories = slices
            .iter()
            .flat_map(|slice| slice.categories.clone())
            .collect::<Vec<_>>();
        let overlap_started = Instant::now();
        for category in &mut categories {
            category.ambiguous_overlap_count = 0;
            category.ambiguous_overlap_bytes = 0;
        }
        super::coverage::route_to_owners(&mut categories);
        let overlap = resolve_scan_overlaps(&mut categories, registry);
        let physical = super::shared_storage::audit(&mut categories, environment);
        let overlap_duration_ms = overlap_started
            .elapsed()
            .as_millis()
            .min(u128::from(u64::MAX)) as u64;

        let mut total_bytes = 0u64;
        let mut cleanable_bytes = 0u64;
        let mut safe_bytes = 0u64;
        let mut rebuild_bytes = 0u64;
        let mut manual_bytes = 0u64;
        let mut skipped_entry_count = 0u64;
        let mut incomplete_item_count = 0u64;
        let mut eligibility = EligibilitySummary::default();
        let mut suppressed_duplicate_count = 0u64;
        let mut suppressed_duplicate_bytes = 0u64;
        let mut incomplete_reasons = Vec::new();
        let mut gaps = Vec::new();
        for category in &categories {
            total_bytes = total_bytes.saturating_add(category.total_bytes);
            cleanable_bytes = cleanable_bytes.saturating_add(category.cleanable_bytes);
            safe_bytes = safe_bytes.saturating_add(category.safe_bytes);
            rebuild_bytes = rebuild_bytes.saturating_add(category.rebuild_bytes);
            manual_bytes = manual_bytes.saturating_add(category.manual_bytes);
            skipped_entry_count = skipped_entry_count.saturating_add(category.skipped_entry_count);
            incomplete_item_count =
                incomplete_item_count.saturating_add(category.incomplete_item_count);
            eligibility.merge(&category.eligibility);
            suppressed_duplicate_count =
                suppressed_duplicate_count.saturating_add(category.suppressed_duplicate_count);
            suppressed_duplicate_bytes =
                suppressed_duplicate_bytes.saturating_add(category.suppressed_duplicate_bytes);
            for item in &category.items {
                if let Some(reason) = &item.incomplete_reason {
                    if !incomplete_reasons.contains(reason) {
                        incomplete_reasons.push(reason.clone());
                    }
                }
                if let Some(kind) = scan_gap_kind(item) {
                    add_scan_gap(&mut gaps, kind, 1);
                }
            }
        }
        let cancelled = slices.iter().any(|slice| slice.cancelled);
        if cancelled {
            incomplete_reasons.push("Scan was cancelled before completion".to_string());
            add_scan_gap(&mut gaps, ScanGapKind::Cancelled, 1);
        }
        if physical.incomplete {
            incomplete_reasons.push(
                "Physical storage overlap could not be fully inspected; observed bytes are a range"
                    .into(),
            );
        }
        let quality = if cancelled || physical.incomplete {
            ObservationQuality::Partial
        } else {
            aggregate_quality(categories.iter().map(|category| category.quality))
        };
        let metrics = ScanMetrics {
            duration_ms: slices
                .iter()
                .map(|slice| slice.metrics.duration_ms)
                .fold(overlap_duration_ms, u64::saturating_add),
            visited_entries: slices
                .iter()
                .map(|slice| slice.metrics.visited_entries)
                .fold(0u64, u64::saturating_add),
            directories_read: slices
                .iter()
                .map(|slice| slice.metrics.directories_read)
                .fold(0u64, u64::saturating_add),
            peak_outstanding_directory_tasks: slices
                .iter()
                .map(|slice| slice.metrics.peak_outstanding_directory_tasks)
                .max()
                .unwrap_or_default(),
        };

        Some(ScanResult {
            scan_id: latest.scan_id,
            valid_for_seconds: latest.valid_for_seconds,
            started_at: slices
                .iter()
                .map(|slice| slice.started_at)
                .min()
                .unwrap_or(latest.started_at),
            finished_at: latest.finished_at,
            categories,
            total_bytes,
            cleanable_bytes,
            safe_bytes,
            rebuild_bytes,
            manual_bytes,
            quality,
            incomplete_reasons,
            gaps,
            spans: slices
                .iter()
                .flat_map(|slice| slice.spans.clone())
                .chain(std::iter::once(ScanSpan {
                    source_id: "scan.overlap_merge".into(),
                    duration_ms: overlap_duration_ms,
                }))
                .collect(),
            skipped_entry_count,
            incomplete_item_count,
            eligibility,
            suppressed_duplicate_count,
            suppressed_duplicate_bytes,
            suppressed_overlap_count: overlap.suppressed_count,
            suppressed_overlap_bytes: overlap.suppressed_bytes,
            ambiguous_overlap_count: overlap.ambiguous_count + physical.count,
            ambiguous_overlap_bytes: overlap.ambiguous_bytes.saturating_add(physical.bytes),
            cancelled,
            metrics,
        })
    }
}

/// One thing a scan does for one category.
enum StepKind<'a> {
    Signature(&'a crate::models::Signature),
    PackageCaches,
    LifecycleProviders,
    OwnerProviders,
    Containers,
}

/// What one step found.
#[derive(Default)]
struct StepOutcome {
    items: Vec<ScanItem>,
    spans: Vec<ScanSpan>,
    failures: Vec<crate::cache_providers::CacheProviderFailure>,
    selector_incomplete: bool,
    /// The scan was stopped before this step ended.
    stopped: bool,
}

impl StepOutcome {
    /// Keeps the items a person could act on and streams each to the
    /// interface, until `stop` says the scan was stopped.
    fn keep(
        &mut self,
        items: Vec<ScanItem>,
        events: &ScanEvents<'_>,
        stop: &dyn CancellationProbe,
    ) {
        for item in items {
            if stop.is_cancelled() {
                break;
            }
            let Some(item) = retained(item) else {
                continue;
            };
            events.send(ScanEvent::ItemFound { item: item.clone() });
            self.items.push(item);
        }
    }
}

fn span(source_id: impl Into<String>, started: Instant) -> ScanSpan {
    ScanSpan {
        source_id: source_id.into(),
        duration_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod overlap_tests;
