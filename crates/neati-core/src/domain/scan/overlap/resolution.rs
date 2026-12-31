//! The resolution of one scan's overlapping units, in four steps: fold what
//! discovery already found twice, order the units broadest first, decide each
//! one against the units kept before it, then write the decisions down.
//!
//! Deciding only reads the categories; everything it concludes is applied
//! afterwards, so no verdict depends on a half-updated row.

use super::*;

/// Where one item lives.
#[derive(Clone, Copy)]
struct Position {
    category: usize,
    item: usize,
}

fn item_at(categories: &[CategoryResult], at: Position) -> &ScanItem {
    &categories[at.category].items[at.item]
}

/// A declared unit waiting for its verdict.
struct Candidate {
    key: CleanupUnitIdentity,
    at: Position,
}

/// A unit folded into the row that keeps its location.
struct Suppression {
    unit: Position,
    container: Position,
    fold: Fold,
    /// Its bytes are already stated by a unit folded above it.
    already_counted: bool,
}

/// Why a unit gives up its row.
#[derive(Clone, Copy)]
enum Fold {
    /// Both rules name exactly this unit.
    Duplicate,
    /// Both rules name this unit and disagree about the operation that may run.
    ConflictingDuplicate,
    /// The unit lies inside a completely observed container.
    Contained,
}

/// What one candidate is, against the units kept before it.
#[derive(Default)]
struct Verdict {
    folded_into: Option<(Position, Fold)>,
    /// Its bytes may already be inside a container that keeps its own row.
    ambiguous: bool,
    /// Kept containers that must not claim this unit's bytes for themselves.
    conflicts: Vec<Position>,
}

#[derive(Default)]
struct Decisions {
    suppressed: Vec<Suppression>,
    /// (container, the nested unit it conflicts with).
    conflicts: Vec<(Position, CleanupOverlap)>,
    /// (category, nested bytes) for a containment the resolution kept as two
    /// rows: the nested bytes may already be inside the container's
    /// measurement, so they are stated instead of added as if disjoint.
    ambiguities: Vec<(usize, u64)>,
}

pub(super) fn resolve<F>(
    categories: &mut [CategoryResult],
    overlapped: &[OverlappedDiscovery],
    identity: PathIdentity,
    relationship: F,
    lookup: &mut dyn index::ContainerLookup,
) -> OverlapReport
where
    F: Fn(&ScanItem, &ScanItem) -> Option<UnitRelationship>,
{
    let mut touched = HashSet::new();
    fold_known_discoveries(categories, overlapped, identity, &mut touched);
    let candidates = broadest_first(categories, identity);
    let decisions = decide(categories, candidates, &relationship, lookup);
    let report = apply(categories, decisions, &mut touched);
    settle(categories, touched);
    report
}

/// Folds what the scan already recognized as another rule's unit.
///
/// Duplicate discoveries can be numerous when catalog rules share a root, so
/// each retained identity is resolved once rather than searching every category
/// and normalizing every item for each duplicate.
fn fold_known_discoveries(
    categories: &mut [CategoryResult],
    overlapped: &[OverlappedDiscovery],
    identity: PathIdentity,
    touched: &mut HashSet<usize>,
) {
    if overlapped.is_empty() {
        return;
    }
    let mut locations = HashMap::new();
    for (category_index, category) in categories.iter().enumerate() {
        for (item_index, item) in category.items.iter().enumerate() {
            locations
                .entry(item.unit_identity(identity))
                .or_insert(Position {
                    category: category_index,
                    item: item_index,
                });
        }
    }
    for discovery in overlapped {
        let Some(&at) = locations.get(&discovery.retained) else {
            continue;
        };
        let overlap = &discovery.overlap;
        let retained = &mut categories[at.category].items[at.item];
        constrain(
            retained,
            overlap.risk,
            overlap.management_mode,
            &overlap.consequence,
        );
        retained.overlaps.push(overlap.clone());
        touched.insert(at.category);
    }
}

/// Every declared unit, broadest first.
fn broadest_first(categories: &[CategoryResult], identity: PathIdentity) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    for (category_index, category) in categories.iter().enumerate() {
        for (item_index, item) in category.items.iter().enumerate() {
            if item.unit.is_declared() {
                candidates.push(Candidate {
                    key: item.unit_identity(identity),
                    at: Position {
                        category: category_index,
                        item: item_index,
                    },
                });
            }
        }
    }
    candidates.sort_by_cached_key(|candidate| {
        let item = item_at(categories, candidate.at);
        (
            candidate.key.components().count(),
            // A rule the current settings do run outranks one whose scope is
            // switched off: a gated rule states what the catalog could find,
            // not what this scan may clean, so it cannot take the location's
            // surviving row away from the rule that is actually running.
            !item.gate.is_open(),
            retention_priority(item),
            candidate.key.clone(),
        )
    });
    candidates
}

fn decide<F>(
    categories: &[CategoryResult],
    candidates: Vec<Candidate>,
    relationship: &F,
    lookup: &mut dyn index::ContainerLookup,
) -> Decisions
where
    F: Fn(&ScanItem, &ScanItem) -> Option<UnitRelationship>,
{
    let mut decisions = Decisions::default();
    let mut retained: Vec<Candidate> = Vec::new();
    let mut suppressed_keys = index::FoldedKeys::default();
    let mut reachable: Vec<usize> = Vec::new();
    for candidate in candidates {
        // Candidates are visited broadest-first, so a unit inside a unit that
        // was folded already is part of that unit's bytes: it is folded too,
        // but contributes them once.
        let already_counted = suppressed_keys.contains_within(&candidate.key);
        let item = item_at(categories, candidate.at);
        lookup.candidates(&candidate.key, item, retained.len(), &mut reachable);
        let verdict = judge(
            categories,
            &candidate,
            reachable.iter().map(|&position| &retained[position]),
            relationship,
        );
        if let Some((container, fold)) = verdict.folded_into {
            decisions.suppressed.push(Suppression {
                unit: candidate.at,
                container,
                fold,
                already_counted,
            });
            if !already_counted {
                suppressed_keys.insert(candidate.key);
            }
            continue;
        }
        if verdict.ambiguous {
            decisions
                .ambiguities
                .push((candidate.at.category, item.observed_bytes()));
        }
        decisions
            .conflicts
            .extend(verdict.conflicts.into_iter().map(|container| {
                let mut conflict = CleanupOverlap::of(item);
                conflict.authority_conflict = true;
                (container, conflict)
            }));
        lookup.retain(retained.len(), &candidate.key, item);
        retained.push(candidate);
    }
    decisions
}

/// Compares a candidate with the kept units it can reach, in retention order,
/// until one of them takes it in.
fn judge<'a, F>(
    categories: &[CategoryResult],
    candidate: &Candidate,
    reachable: impl Iterator<Item = &'a Candidate>,
    relationship: &F,
) -> Verdict
where
    F: Fn(&ScanItem, &ScanItem) -> Option<UnitRelationship>,
{
    let item = item_at(categories, candidate.at);
    let mut verdict = Verdict::default();
    // The last container whose authority disagrees is the one that states it.
    let mut authority_conflict = None;
    for outer in reachable {
        let container = item_at(categories, outer.at);
        let relation = relationship(item, container)
            .unwrap_or_else(|| relationship_by_path(&candidate.key, &outer.key));
        let fold = match relation {
            UnitRelationship::Equivalent => Fold::Duplicate,
            UnitRelationship::EquivalentConflict => Fold::ConflictingDuplicate,
            UnitRelationship::Contained
                if completely_observed(container)
                    && (container.gate.is_open() || !item.gate.is_open()) =>
            {
                if !containment_authority_is_compatible(container, item) {
                    authority_conflict = Some(outer.at);
                    verdict.ambiguous = true;
                    continue;
                }
                Fold::Contained
            }
            UnitRelationship::AuthorityConflict if completely_observed(container) => {
                authority_conflict = Some(outer.at);
                verdict.ambiguous = true;
                continue;
            }
            UnitRelationship::Contained | UnitRelationship::AuthorityConflict => {
                // Containment the resolution cannot fold: a partial walk
                // cannot prove which entries it measured, and a gated
                // container must not absorb a rule the settings do run.
                // The nested unit keeps its own row. An active broader
                // item is blocked from cleanup because otherwise both
                // rows could claim the same reclaimable bytes.
                verdict.ambiguous = true;
                if container.gate.is_open() && item.gate.is_open() {
                    verdict.conflicts.push(outer.at);
                }
                continue;
            }
            UnitRelationship::SharedStorage => {
                verdict.ambiguous = true;
                continue;
            }
            UnitRelationship::Distinct => continue,
        };
        verdict.folded_into = Some((outer.at, fold));
        return verdict;
    }
    verdict.conflicts.extend(authority_conflict);
    verdict
}

fn relationship_by_path(
    candidate: &CleanupUnitIdentity,
    outer: &CleanupUnitIdentity,
) -> UnitRelationship {
    if candidate == outer {
        UnitRelationship::Equivalent
    } else if candidate.is_within(outer) {
        UnitRelationship::Contained
    } else {
        UnitRelationship::Distinct
    }
}

fn apply(
    categories: &mut [CategoryResult],
    decisions: Decisions,
    touched: &mut HashSet<usize>,
) -> OverlapReport {
    let mut report = OverlapReport::default();
    for (category_index, bytes) in decisions.ambiguities {
        let category = &mut categories[category_index];
        category.ambiguous_overlap_count += 1;
        category.ambiguous_overlap_bytes += bytes;
        report.ambiguous_count += 1;
        report.ambiguous_bytes += bytes;
        touched.insert(category_index);
    }
    for (container, conflict) in decisions.conflicts {
        categories[container.category].items[container.item]
            .overlaps
            .push(conflict);
        touched.insert(container.category);
    }

    let mut removed: HashMap<usize, Vec<usize>> = HashMap::new();
    for suppression in decisions.suppressed {
        fold_into_container(categories, &suppression, &mut report);
        touched.insert(suppression.container.category);
        touched.insert(suppression.unit.category);
        removed
            .entry(suppression.unit.category)
            .or_default()
            .push(suppression.unit.item);
    }
    for (category_index, mut items) in removed {
        items.sort_unstable_by(|left, right| right.cmp(left));
        items.dedup();
        for item_index in items {
            categories[category_index].items.remove(item_index);
        }
    }
    report
}

/// Moves a suppressed unit's provenance and constraints onto the row that
/// keeps the location, and counts its bytes where they are now stated.
fn fold_into_container(
    categories: &mut [CategoryResult],
    suppression: &Suppression,
    report: &mut OverlapReport,
) {
    let unit = &mut categories[suppression.unit.category].items[suppression.unit.item];
    let bytes = unit.observed_bytes();
    let mut entry = CleanupOverlap::of(unit);
    entry.authority_conflict = matches!(suppression.fold, Fold::ConflictingDuplicate);
    let (risk, management_mode) = (unit.risk, unit.cache_metadata.management_mode);
    let consequence = unit.cache_metadata.consequence.clone();
    // Anything already folded into the suppressed unit travels with it, so
    // provenance survives more than one level of nesting.
    let carried = std::mem::take(&mut unit.overlaps);

    let category = &mut categories[suppression.container.category];
    let container = &mut category.items[suppression.container.item];
    // A rule whose scope is switched off is recorded as provenance and nothing
    // more: it is not authority over the location in this scan.
    let constrains = entry.gate.is_open();
    container.overlaps.push(entry);
    container.overlaps.extend(carried);
    if constrains {
        constrain(container, risk, management_mode, &consequence);
    }
    match suppression.fold {
        Fold::Duplicate | Fold::ConflictingDuplicate => {
            category.suppressed_duplicate_count += 1;
            category.suppressed_duplicate_bytes += bytes;
        }
        Fold::Contained => {
            category.suppressed_overlap_count += 1;
            report.suppressed_count += 1;
            // A unit inside a unit that was folded already states the same
            // bytes: the count says how many units were folded, and the byte
            // total counts each location once so it can be reconciled against
            // `total_bytes`.
            if !suppression.already_counted {
                category.suppressed_overlap_bytes += bytes;
                report.suppressed_bytes += bytes;
            }
        }
    }
}

/// Holds a kept row to the stricter of its own rule and a folded one.
fn constrain(
    kept: &mut ScanItem,
    risk: RiskTier,
    management_mode: CacheManagementMode,
    consequence: &str,
) {
    kept.risk = kept.risk.max(risk);
    kept.cache_metadata.management_mode =
        stricter_management_mode(kept.cache_metadata.management_mode, management_mode);
    if risk == kept.risk && !consequence.is_empty() {
        kept.cache_metadata.consequence = consequence.to_string();
    }
}

fn settle(categories: &mut [CategoryResult], touched: HashSet<usize>) {
    for category_index in touched {
        let category = &mut categories[category_index];
        for item in &mut category.items {
            // The verdict is re-derived from the item's facts, which now
            // include the rules that described the same location: the strictest
            // one applies, and a selection the new verdict no longer supports
            // is dropped here rather than at plan time.
            if !item.overlaps.is_empty() {
                item.rederive_disposition();
            }
        }
        category.recompute_accounting();
    }
}
