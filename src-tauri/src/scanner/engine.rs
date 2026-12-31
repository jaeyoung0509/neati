use super::observation::{ScanLimits, TraversalCounters, WalkContext};
use crate::applications::RunningApplications;
use crate::cache_providers::{CacheProviderRegistry, CacheProviderScanner};
use crate::cleaner::LifecycleProviderRegistry;
use crate::docker::DockerAdapter;
use crate::execution_budget::shared_scan_pool;
use crate::models::{
    resolve_unit_overlaps_indexed, CancellationProbe, Category, CategoryResult, EligibilitySummary,
    ObservationQuality, PathIdentity, RiskTier, ScanEvent, ScanGap, ScanGapKind, ScanItem,
    ScanRequest, ScanResult, UnitRelationship,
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
mod report;
use lanes::ScanEvents;
use report::{ScanFacts, ScanLevelGaps, SettledCategories};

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

/// What a scan reads: the catalog, the providers that own their stores, and the
/// environment every path, exclusion and tool resolves through. Which providers
/// exist is decided by the caller that owns them, not by the scan.
#[derive(Clone, Copy)]
pub struct ScanSources<'a> {
    pub registry: &'a SignatureRegistry,
    pub lifecycle_providers: &'a LifecycleProviderRegistry,
    pub owner_providers: &'a crate::cleaner::OwnerProviderRegistry,
    pub environment: &'a PlatformEnvironment,
}

const ALL_CATEGORIES: [Category; 4] = [
    Category::Ai,
    Category::Developer,
    Category::Container,
    Category::System,
];

impl ScanEngine {
    /// Executes a full or filtered scan across all categories, emitting
    /// streaming events.
    pub fn scan<F>(
        sources: &ScanSources<'_>,
        request: &ScanRequest,
        cancellation: &dyn CancellationProbe,
        on_event: F,
    ) -> ScanResult
    where
        F: FnMut(ScanEvent) + Send,
    {
        Self::scan_observing(
            sources,
            request,
            cancellation,
            &RunningApplications::probe,
            on_event,
        )
    }

    /// [`Self::scan`] with a stated process table instead of this machine's.
    /// Tests use it so that an open application cannot change their result
    /// (#563); it scans the same way and authorizes nothing.
    pub fn scan_observing<F>(
        sources: &ScanSources<'_>,
        request: &ScanRequest,
        cancellation: &dyn CancellationProbe,
        observe_applications: &dyn Fn() -> RunningApplications,
        on_event: F,
    ) -> ScanResult
    where
        F: FnMut(ScanEvent) + Send,
    {
        Self::scan_with_cache_providers(
            sources,
            &CacheProviderRegistry,
            request,
            cancellation,
            observe_applications,
            on_event,
        )
    }

    pub(crate) fn scan_with_cache_providers<F>(
        sources: &ScanSources<'_>,
        cache_providers: &dyn CacheProviderScanner,
        request: &ScanRequest,
        cancellation: &dyn CancellationProbe,
        observe_applications: &dyn Fn() -> RunningApplications,
        mut on_event: F,
    ) -> ScanResult
    where
        F: FnMut(ScanEvent) + Send,
    {
        let facts = ScanFacts {
            scan_id: Uuid::new_v4().to_string(),
            valid_for_seconds: ScanResult::VALID_FOR_SECONDS,
            started_at: unix_now(),
        };
        let started = Instant::now();
        // Every lane reports through one ordered channel.
        let events = ScanEvents::new(&mut on_event);
        events.send(ScanEvent::Started {
            scan_id: facts.scan_id.clone(),
        });

        let categories = request.categories.as_deref().unwrap_or(&ALL_CATEGORIES);
        // One process-table pass for the whole scan: the scan asks which
        // application bundles are running, and every signature sees the same
        // answer.
        let process_started = Instant::now();
        let running_apps = observe_applications();
        let process_span = span("scan.process_snapshot", process_started);
        // Reuse the explicitly bounded shared scan pool (see
        // `execution_budget`); never expand pools per request.
        let pool_started = Instant::now();
        let pool = shared_scan_pool();
        let pool_span = span("scan.pool_startup", pool_started);
        // Extra AI tool profiles: observation-only entries with unregistered
        // ids, snapshotted so this scan sees one consistent profile list.
        let profile_overlay = sources.registry.profile_overlay();
        let steps = plan_steps(sources.registry, request, categories, &profile_overlay);

        let counters = TraversalCounters::default();
        let run = ScanRun {
            sources,
            cache_providers,
            request,
            cancellation,
            running_apps: &running_apps,
            pool,
            counters: &counters,
            measurements: super::measurement_memo::MeasurementMemo::default(),
            events: &events,
            announced: categories
                .iter()
                .map(|category| (*category, std::sync::Once::new()))
                .collect(),
        };
        let outcomes = lanes::run_steps(
            &steps,
            &start_order(&steps),
            lanes::SCAN_LANES,
            cancellation,
            &|index, step| run.step(index, step),
        );

        let mut collected = Collected::from_outcomes(categories, &steps, outcomes);
        collected.level.cancelled |= cancellation.is_cancelled();
        let settled =
            SettledCategories::settle(collected.categories, sources.registry, sources.environment);
        // The per-category events carry the totals the resolution settled: a
        // category that folded an overlapping unit away reports what it now
        // accounts for, not what it held mid-scan.
        for category in &settled.categories {
            if collected.finished.contains(&category.category) {
                events.send(ScanEvent::CategoryFinished {
                    category: category.category,
                    bytes: category.total_bytes,
                    item_count: category.items.len(),
                });
            }
        }

        let spans = [process_span, pool_span]
            .into_iter()
            .chain(collected.spans)
            .chain(settled.spans.iter().cloned())
            .collect();
        let result = settled.into_result(
            facts,
            collected.level,
            spans,
            unix_now(),
            ScanMetrics {
                duration_ms: elapsed_ms(started),
                visited_entries: counters.visited_entries(),
                directories_read: counters.directories_read(),
                peak_outstanding_directory_tasks: counters.peak_outstanding_directory_tasks(),
            },
        );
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
    /// earlier observation. What a slice could not cover stays stated.
    pub fn merge_slices(
        registry: &SignatureRegistry,
        environment: &PlatformEnvironment,
        slices: &[ScanResult],
    ) -> Option<ScanResult> {
        let latest = slices.last()?;
        let merge_started = Instant::now();
        let mut categories = slices
            .iter()
            .flat_map(|slice| slice.categories.clone())
            .collect::<Vec<_>>();
        for category in &mut categories {
            category.ambiguous_overlap_count = 0;
            category.ambiguous_overlap_bytes = 0;
        }
        let settled = SettledCategories::settle(categories, registry, environment);
        let merge_span = span("scan.overlap_merge", merge_started);

        let total = |of: fn(&ScanMetrics) -> u64| {
            slices
                .iter()
                .map(|slice| of(&slice.metrics))
                .fold(0, u64::saturating_add)
        };
        let metrics = ScanMetrics {
            duration_ms: total(|metrics| metrics.duration_ms)
                .saturating_add(merge_span.duration_ms),
            visited_entries: total(|metrics| metrics.visited_entries),
            directories_read: total(|metrics| metrics.directories_read),
            peak_outstanding_directory_tasks: slices
                .iter()
                .map(|slice| slice.metrics.peak_outstanding_directory_tasks)
                .max()
                .unwrap_or_default(),
        };
        let facts = ScanFacts {
            scan_id: latest.scan_id.clone(),
            valid_for_seconds: latest.valid_for_seconds,
            started_at: slices
                .iter()
                .map(|slice| slice.started_at)
                .min()
                .unwrap_or(latest.started_at),
        };
        let spans = slices
            .iter()
            .flat_map(|slice| slice.spans.clone())
            .chain(std::iter::once(merge_span))
            .collect();
        Some(settled.into_result(
            facts,
            ScanLevelGaps::across(slices),
            spans,
            latest.finished_at,
            metrics,
        ))
    }
}

/// One category's step: what is read, and which category it reports to.
type Step<'a> = (Category, StepKind<'a>);

/// Everything a scan reads, in catalog order.
fn plan_steps<'a>(
    registry: &'a SignatureRegistry,
    request: &ScanRequest,
    categories: &[Category],
    profile_overlay: &'a [crate::models::Signature],
) -> Vec<Step<'a>> {
    let mut steps = Vec::new();
    for &category in categories {
        // Discovery and eligibility are decided separately: the registry
        // returns what this scope looks at, and the gate states what the
        // scope permits for each unit that is found.
        let profiles = profile_overlay.iter().filter(|signature| {
            signature.category == category && signature.supports_current_platform()
        });
        steps.extend(
            registry
                .by_category_for_mode(category, request.intensive_cleanup)
                .into_iter()
                .chain(profiles)
                .filter(|signature| !request.excluded_signatures.contains(&signature.id))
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
    steps
}

/// The steps that wait for another program begin first, so their wait overlaps
/// with the walks instead of following them.
fn start_order(steps: &[Step<'_>]) -> Vec<usize> {
    let (waiting, walking): (Vec<usize>, Vec<usize>) =
        (0..steps.len()).partition(|&index| !matches!(steps[index].1, StepKind::Signature(_)));
    [waiting, walking].concat()
}

/// What every step of one running scan shares.
struct ScanRun<'a, 'e> {
    sources: &'a ScanSources<'a>,
    cache_providers: &'a dyn CacheProviderScanner,
    request: &'a ScanRequest,
    cancellation: &'a dyn CancellationProbe,
    running_apps: &'a RunningApplications,
    pool: Option<&'a rayon::ThreadPool>,
    /// What turns the walk's stated bounds into a measurement: the peak
    /// outstanding directory-task count is reported to the interface.
    counters: &'a TraversalCounters,
    /// A root two rules name with the same measurement parameters is walked
    /// once per scan (#493), unless both rules reach it at the same moment.
    measurements: super::measurement_memo::MeasurementMemo,
    events: &'a ScanEvents<'e>,
    announced: Vec<(Category, std::sync::Once)>,
}

impl ScanRun<'_, '_> {
    fn step(&self, index: usize, (category, kind): &Step<'_>) -> StepOutcome {
        if let Some((_, once)) = self.announced.iter().find(|(of, _)| of == category) {
            once.call_once(|| {
                self.events.send(ScanEvent::CategoryStarted {
                    category: *category,
                });
            });
        }
        let progress = lanes::StepProgress {
            index,
            events: self.events,
        };
        let context = WalkContext::new(
            self.sources.environment,
            self.cancellation,
            ScanLimits::default(),
            self.counters,
            &progress,
        );
        let mut outcome = match kind {
            StepKind::Signature(signature) => self.signature(signature, context),
            StepKind::PackageCaches => self.package_caches(&context),
            StepKind::LifecycleProviders => self.lifecycle_providers(*category),
            StepKind::OwnerProviders => self.owner_providers(*category, &progress),
            StepKind::Containers => self.containers(),
        };
        outcome.stopped |= self.cancellation.is_cancelled();
        self.events.step_finished(index);
        outcome
    }

    /// Filesystem signatures.
    fn signature(
        &self,
        signature: &crate::models::Signature,
        context: WalkContext<'_>,
    ) -> StepOutcome {
        let started = Instant::now();
        let context = context
            .for_structured_state_policy(signature.structured_state_policy())
            .with_measurement_memo(&self.measurements);
        let mut scanned = DirectoryScanner::scan_signature_with_context(
            signature,
            self.pool,
            &context,
            signature.eligibility_gate(self.request.intensive_cleanup),
            self.running_apps,
        );
        let use_started = Instant::now();
        apply_signature_owner_state(&mut scanned.items, signature, self.running_apps);
        let mut outcome = StepOutcome {
            spans: vec![
                span(
                    format!("{}.owner_state_projection", signature.id),
                    use_started,
                ),
                span(signature.id.clone(), started),
            ],
            selector_incomplete: scanned.selector_incomplete,
            ..StepOutcome::default()
        };
        outcome.spans.extend(scanned.spans);
        outcome.keep(scanned.items, self.events, &crate::models::NeverCancelled);
        outcome
    }

    /// Tool-owned package caches apply the request contract before discovery
    /// and report command/measurement coverage explicitly.
    fn package_caches(&self, context: &WalkContext<'_>) -> StepOutcome {
        let started = Instant::now();
        let scanned = self.cache_providers.scan_items(
            self.sources.registry,
            &self.request.excluded_signatures,
            context,
        );
        let mut outcome = StepOutcome {
            spans: vec![span("cache_providers", started)],
            failures: scanned.failures,
            stopped: scanned.cancelled,
            ..StepOutcome::default()
        };
        outcome.spans.extend(scanned.spans);
        outcome.keep(scanned.items, self.events, &crate::models::NeverCancelled);
        outcome
    }

    /// Lifecycle providers own stores no path-shaped rule may touch. Their
    /// candidates are discovered here — in the category their catalog entry
    /// declares — and are never auto-selected.
    fn lifecycle_providers(&self, category: Category) -> StepOutcome {
        let started = Instant::now();
        let items = self.sources.lifecycle_providers.scan_items(
            self.sources.registry,
            category,
            self.request.intensive_cleanup,
            &self.request.excluded_signatures,
            self.sources.environment,
        );
        let mut outcome = StepOutcome::timed(span(
            format!("lifecycle_providers.{category:?}").to_lowercase(),
            started,
        ));
        outcome.keep(items, self.events, self.cancellation);
        outcome
    }

    /// Owner-scoped providers enumerate the units of a store whose semantics
    /// only its owner knows. Every one of them is offered for explicit
    /// selection. They read the scan's own process snapshot and open-file
    /// verdicts, run side by side on the shared pool, and name the store they
    /// are reading while they read it (#493).
    fn owner_providers(
        &self,
        category: Category,
        progress: &dyn super::observation::RootProgressSink,
    ) -> StepOutcome {
        let mut outcome = StepOutcome::default();
        let items = self.sources.owner_providers.scan_items_in(
            self.sources.registry,
            category,
            self.request.intensive_cleanup,
            &self.request.excluded_signatures,
            self.sources.environment,
            &crate::cleaner::OwnerScan::of_scan(self.running_apps, self.cancellation, self.pool),
            &mut outcome.spans,
            progress,
        );
        outcome.keep(items, self.events, self.cancellation);
        outcome
    }

    /// Typed container adapters report cleanable or observation-only storage.
    fn containers(&self) -> StepOutcome {
        let started = Instant::now();
        let items = DockerAdapter::scan_items(self.sources.environment)
            .into_iter()
            .chain(OrbStackAdapter::scan_items(self.sources.environment))
            .collect();
        let mut outcome = StepOutcome::timed(span("containers", started));
        outcome.keep(items, self.events, self.cancellation);
        outcome
    }
}

/// The steps' outcomes as categories, before their locations are counted once.
#[derive(Default)]
struct Collected {
    categories: Vec<CategoryResult>,
    /// Categories whose every step ended before a stop.
    finished: Vec<Category>,
    spans: Vec<ScanSpan>,
    level: ScanLevelGaps,
}

impl Collected {
    /// Reads the outcomes in catalog order. A stopped scan reports the
    /// categories it reached.
    fn from_outcomes(
        categories: &[Category],
        steps: &[Step<'_>],
        outcomes: Vec<Option<StepOutcome>>,
    ) -> Self {
        let mut collected = Self::default();
        let mut outcomes = steps.iter().zip(outcomes).peekable();
        for &category in categories {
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
                collected.spans.extend(outcome.spans);
                collected.level.selector_stopped |= outcome.selector_incomplete;
                for failure in outcome.failures {
                    incomplete = true;
                    collected
                        .level
                        .provider_failed(failure.kind, failure.reason);
                }
                for item in outcome.items {
                    accumulator.push(item);
                }
            }
            collected.level.cancelled |= !finished;
            if !reached {
                continue;
            }
            if finished {
                collected.finished.push(category);
            }
            collected.categories.push(accumulator.finalize(
                category,
                (!finished || incomplete).then_some(ObservationQuality::Partial),
            ));
        }
        collected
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
    fn timed(span: ScanSpan) -> Self {
        Self {
            spans: vec![span],
            ..Self::default()
        }
    }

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
        duration_ms: elapsed_ms(started),
    }
}

fn elapsed_ms(started: Instant) -> u64 {
    started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod overlap_tests;
