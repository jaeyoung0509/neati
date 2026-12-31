//! How a scan's categories become its result.
//!
//! One scan and a scan resumed in slices account for their categories the same
//! way: locations are counted once across the whole result, the totals are
//! read from the settled categories, and every gap the result has is stated.
//! Both build their [`ScanResult`] here, so neither can leave out a number or a
//! gap the other one reports.

use super::{add_scan_gap, aggregate_quality, resolve_scan_overlaps, scan_gap_kind, span};
use crate::models::{
    CategoryResult, EligibilitySummary, ObservationQuality, ScanGap, ScanGapKind, ScanResult,
};
use crate::signatures::SignatureRegistry;
use neati_core::domain::scan::ScanSpan;
use neati_core::domain::ScanMetrics;
use neati_platform::PlatformEnvironment;
use std::time::Instant;

const CANCELLED: &str = "Scan was cancelled before completion";
const SELECTOR_STOPPED: &str =
    "A pattern's traversal stopped before it covered every root it names";
const PHYSICAL_UNKNOWN: &str =
    "Physical storage overlap could not be fully inspected; observed bytes are a range";

/// What a scan could not cover that no retained item states.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct ScanLevelGaps {
    /// Why a tool that owns a store could not be asked about it, once each.
    pub(super) reasons: Vec<String>,
    pub(super) gaps: Vec<ScanGap>,
    pub(super) selector_stopped: bool,
    pub(super) cancelled: bool,
}

impl ScanLevelGaps {
    pub(super) fn provider_failed(&mut self, kind: ScanGapKind, reason: String) {
        add_scan_gap(&mut self.gaps, kind, 1);
        self.note(reason);
    }

    fn note(&mut self, reason: String) {
        if !self.reasons.contains(&reason) {
            self.reasons.push(reason);
        }
    }

    /// The scan-level gaps a finished result reports: what is left of its
    /// reasons and gaps once those of its own items are taken away.
    fn of(result: &ScanResult) -> Self {
        let (item_reasons, item_gaps) = item_gaps(&result.categories);
        let mut left = Self {
            cancelled: result.cancelled,
            ..Self::default()
        };
        for reason in &result.incomplete_reasons {
            match reason.as_str() {
                CANCELLED | PHYSICAL_UNKNOWN => {}
                SELECTOR_STOPPED => left.selector_stopped = true,
                _ if item_reasons.contains(reason) => {}
                _ => left.note(reason.clone()),
            }
        }
        for gap in &result.gaps {
            let of_items = item_gaps
                .iter()
                .find(|item_gap| item_gap.kind == gap.kind)
                .map_or(0, |item_gap| item_gap.count);
            let of_stop = u64::from(result.cancelled && gap.kind == ScanGapKind::Cancelled);
            let count = gap.count.saturating_sub(of_items).saturating_sub(of_stop);
            if count > 0 {
                add_scan_gap(&mut left.gaps, gap.kind, count);
            }
        }
        left
    }

    /// The scan-level gaps of every slice together.
    pub(super) fn across(slices: &[ScanResult]) -> Self {
        let mut all = Self::default();
        for slice in slices.iter().map(Self::of) {
            all.cancelled |= slice.cancelled;
            all.selector_stopped |= slice.selector_stopped;
            for reason in slice.reasons {
                all.note(reason);
            }
            for gap in slice.gaps {
                add_scan_gap(&mut all.gaps, gap.kind, gap.count);
            }
        }
        all
    }
}

/// The reasons and gaps the retained items state, each reason once.
fn item_gaps(categories: &[CategoryResult]) -> (Vec<String>, Vec<ScanGap>) {
    let mut reasons = Vec::new();
    let mut gaps = Vec::new();
    for item in categories.iter().flat_map(|category| &category.items) {
        if let Some(reason) = &item.incomplete_reason {
            if !reasons.contains(reason) {
                reasons.push(reason.clone());
            }
        }
        if let Some(kind) = scan_gap_kind(item) {
            add_scan_gap(&mut gaps, kind, 1);
        }
    }
    (reasons, gaps)
}

/// When a scan ran and what it did, which its categories do not say.
pub(super) struct ScanFacts {
    pub(super) scan_id: String,
    pub(super) valid_for_seconds: u32,
    pub(super) started_at: u64,
}

/// Categories whose locations are each counted once, with what that took.
pub(super) struct SettledCategories {
    pub(super) categories: Vec<CategoryResult>,
    pub(super) spans: Vec<ScanSpan>,
    overlap: neati_core::domain::scan::OverlapReport,
    physical: crate::scanner::shared_storage::SharedStorageReport,
}

impl SettledCategories {
    /// Counting a location once is a decision about the whole result: a unit
    /// inside a broader one is that unit's provenance, not a second total, and
    /// the broader unit can be in another category. The categories are restated
    /// before any number derived from them is reported.
    pub(super) fn settle(
        mut categories: Vec<CategoryResult>,
        registry: &SignatureRegistry,
        environment: &PlatformEnvironment,
    ) -> Self {
        let overlap_started = Instant::now();
        crate::scanner::coverage::route_to_owners(&mut categories);
        let overlap = resolve_scan_overlaps(&mut categories, registry);
        let overlap_span = span("scan.overlap_resolution", overlap_started);
        let physical_started = Instant::now();
        let physical = crate::scanner::shared_storage::audit(&mut categories, environment);
        let physical_span = span("scan.physical_overlap_audit", physical_started);
        Self {
            categories,
            spans: vec![overlap_span, physical_span],
            overlap,
            physical,
        }
    }

    pub(super) fn into_result(
        self,
        facts: ScanFacts,
        level: ScanLevelGaps,
        spans: Vec<ScanSpan>,
        finished_at: u64,
        metrics: ScanMetrics,
    ) -> ScanResult {
        let Self {
            categories,
            overlap,
            physical,
            ..
        } = self;
        // Item-derived gaps already contribute their own observation quality,
        // including the all-unavailable case. Only scan-level incompleteness
        // that is not represented by a retained item must force Partial.
        let quality = if level.cancelled
            || level.selector_stopped
            || !level.gaps.is_empty()
            || physical.incomplete
        {
            ObservationQuality::Partial
        } else {
            aggregate_quality(categories.iter().map(|category| category.quality))
        };

        let ScanLevelGaps {
            reasons: mut incomplete_reasons,
            mut gaps,
            selector_stopped,
            cancelled,
        } = level;
        if physical.incomplete {
            incomplete_reasons.push(PHYSICAL_UNKNOWN.into());
        }
        let (item_reasons, item_gaps) = item_gaps(&categories);
        for reason in item_reasons {
            if !incomplete_reasons.contains(&reason) {
                incomplete_reasons.push(reason);
            }
        }
        for gap in item_gaps {
            add_scan_gap(&mut gaps, gap.kind, gap.count);
        }
        if cancelled {
            incomplete_reasons.push(CANCELLED.into());
            add_scan_gap(&mut gaps, ScanGapKind::Cancelled, 1);
        }
        if selector_stopped {
            incomplete_reasons.push(SELECTOR_STOPPED.into());
        }

        let total =
            |of: fn(&CategoryResult) -> u64| categories.iter().map(of).fold(0, u64::saturating_add);
        let mut eligibility = EligibilitySummary::default();
        for category in &categories {
            eligibility.merge(&category.eligibility);
        }
        ScanResult {
            scan_id: facts.scan_id,
            valid_for_seconds: facts.valid_for_seconds,
            started_at: facts.started_at,
            finished_at,
            total_bytes: total(|category| category.total_bytes),
            cleanable_bytes: total(|category| category.cleanable_bytes),
            safe_bytes: total(|category| category.safe_bytes),
            rebuild_bytes: total(|category| category.rebuild_bytes),
            manual_bytes: total(|category| category.manual_bytes),
            quality,
            incomplete_reasons,
            gaps,
            spans,
            skipped_entry_count: total(|category| category.skipped_entry_count),
            incomplete_item_count: total(|category| category.incomplete_item_count),
            eligibility,
            suppressed_duplicate_count: total(|category| category.suppressed_duplicate_count),
            suppressed_duplicate_bytes: total(|category| category.suppressed_duplicate_bytes),
            suppressed_overlap_count: overlap.suppressed_count,
            suppressed_overlap_bytes: overlap.suppressed_bytes,
            ambiguous_overlap_count: overlap.ambiguous_count + physical.count,
            ambiguous_overlap_bytes: overlap.ambiguous_bytes.saturating_add(physical.bytes),
            cancelled,
            metrics,
            categories,
        }
    }
}
