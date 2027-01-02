//! Counting a location once when more than one rule describes it.
//!
//! A catalog can describe the same storage twice: two signatures can name one
//! cache directory, and a broader rule can name a directory that contains a
//! unit a narrower rule already enumerated. Counting both would report a total
//! no user could reconcile with their disk, and a plan built from both would
//! claim to reclaim the same bytes twice.
//!
//! The resolution here is the accounting decision only: the broader unit keeps
//! the bytes — it is the object a plan would delete — and every unit inside it
//! becomes provenance on it. Nothing is discarded. The suppressed unit's own
//! verdict travels with the provenance, so the surviving unit is judged by the
//! strictest rule that described the location, and the interface can say which
//! rule imposed that verdict and how many bytes are accounted for this way.

use super::{
    CacheManagementMode, CacheSizeSemantics, CategoryResult, CleanupEligibility,
    CleanupUnitIdentity, CleanupUnitKind, EligibilityGate, OwnershipConfidence, PathIdentity,
    ScanItem,
};
use crate::domain::RiskTier;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

mod index;
mod resolution;
pub use index::OverlapAnchors;

/// One other catalog rule that named the same location.
///
/// The entry is provenance, not a second target: its bytes are already counted
/// by the unit that carries it, and its verdict is what the container's
/// disposition is re-derived with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct CleanupOverlap {
    pub signature_id: String,
    pub name: String,
    pub unit_path: String,
    pub eligibility: CleanupEligibility,
    #[serde(default = "default_overlap_risk")]
    pub risk: RiskTier,
    #[serde(default)]
    pub management_mode: CacheManagementMode,
    #[serde(default)]
    pub consequence: String,
    #[serde(default)]
    pub unit_kind: CleanupUnitKind,
    /// The gate the other rule was discovered under.
    ///
    /// A rule whose scope is switched off is discovered for visibility, not for
    /// authority: it must not withhold, downgrade, or constrain the rule that
    /// the current settings do run.
    #[serde(default)]
    pub gate: EligibilityGate,
    /// This overlap prevents the broader item from authorizing generic cleanup.
    ///
    /// That can be an operation-authority disagreement, or unresolved coverage:
    /// when a partial container and a complete nested observation may share
    /// bytes, the broader item cannot independently claim those same bytes as
    /// reclaimable.
    #[serde(default)]
    pub authority_conflict: bool,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub observed_bytes: u64,
}

impl CleanupOverlap {
    /// The provenance of one item that did not count its own bytes.
    pub fn of(item: &ScanItem) -> Self {
        Self {
            signature_id: item.signature_id.clone(),
            name: item.name.clone(),
            unit_path: item.unit.path.clone(),
            eligibility: item.disposition.eligibility,
            risk: item.risk,
            management_mode: item.cache_metadata.management_mode,
            consequence: item.cache_metadata.consequence.clone(),
            unit_kind: item.unit.kind,
            gate: item.gate,
            authority_conflict: false,
            observed_bytes: item.observed_bytes(),
        }
    }
}

fn default_overlap_risk() -> RiskTier {
    RiskTier::Safe
}

/// A discovery whose bytes a unit found earlier already counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlappedDiscovery {
    /// The identity of the unit that counted these bytes.
    pub retained: CleanupUnitIdentity,
    pub overlap: CleanupOverlap,
}

/// How much of a scan was reported as another unit's bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OverlapReport {
    pub suppressed_count: u64,
    pub suppressed_bytes: u64,
    /// Containments the resolution kept as two rows. The bytes are counted in
    /// the totals, but they may already be part of the container's measurement,
    /// so the union is between `total_bytes - ambiguous_bytes` and
    /// `total_bytes`.
    pub ambiguous_count: u64,
    pub ambiguous_bytes: u64,
}

/// Route a completely covered observation-only namespace to its existing owner
/// action before the conservative overlap pass. This changes accounting only:
/// the owner's facts, opaque item ID, confirmation and selection stay intact.
/// The caller must verify the registered Manual/OwnerProvider contracts and
/// establish exact directory-entry equivalence, never mere containment or
/// shared physical storage. Ambiguous competing owners are not routed.
pub fn route_exact_observations_to_owners_with<F>(
    categories: &mut [CategoryResult],
    exact_registered_owner: F,
) -> usize
where
    F: Fn(&ScanItem, &ScanItem) -> bool,
{
    let owners: Vec<_> = categories
        .iter()
        .enumerate()
        .flat_map(|(category, result)| {
            result
                .items
                .iter()
                .enumerate()
                .filter_map(move |(index, item)| {
                    ready_owner_for_routing(item).then_some((category, index))
                })
        })
        .collect();
    if owners.is_empty() {
        return 0;
    }
    let mut routes = Vec::new();
    for (category, result) in categories.iter().enumerate() {
        for (index, observation) in result.items.iter().enumerate() {
            if !observation_only_for_routing(observation) {
                continue;
            }
            let mut matching = owners
                .iter()
                .copied()
                .filter(|&(owner_category, owner_index)| {
                    let owner = &categories[owner_category].items[owner_index];
                    owner.ownership == observation.ownership
                        && owner.cache_metadata.provider == observation.cache_metadata.provider
                        && owner.cache_metadata.artifact_kind
                            == observation.cache_metadata.artifact_kind
                        && owner.observed_bytes() >= observation.observed_bytes()
                        && exact_registered_owner(observation, owner)
                });
            if let Some((owner_category, owner_index)) = matching.next() {
                if matching.next().is_none() {
                    routes.push((category, index, owner_category, owner_index));
                }
            }
        }
    }
    let mut removed: HashMap<usize, Vec<usize>> = HashMap::new();
    for &(category, index, owner_category, _) in &routes {
        let bytes = categories[category].items[index].observed_bytes();
        categories[owner_category].suppressed_duplicate_count += 1;
        categories[owner_category].suppressed_duplicate_bytes += bytes;
        removed.entry(category).or_default().push(index);
    }
    for (category, mut indices) in removed {
        indices.sort_unstable_by(|left, right| right.cmp(left));
        for index in indices {
            categories[category].items.remove(index);
        }
        categories[category].recompute_accounting();
    }
    routes.len()
}

fn ready_owner_for_routing(item: &ScanItem) -> bool {
    let bytes = item.observed_bytes();
    let ready = item.exists
        && item.unit.is_declared()
        && item.unit.kind == CleanupUnitKind::ProviderAction
        && item.lifecycle_provider_action
        && item.cache_metadata.management_mode == CacheManagementMode::ToolManaged
        && item.cache_metadata.size_semantics != CacheSizeSemantics::Informational
        && item.size.allocated.is_some()
        && item.ownership.confidence == OwnershipConfidence::Declared
        && !item.ownership.owner.is_empty()
        && item.gate.is_open()
        && !item.owner_running
        && item.structured_state.is_none()
        && item.provider_restriction.is_none()
        && item.age.is_none()
        && item.stale.is_none()
        && item.overlaps.is_empty()
        && completely_observed(item)
        && bytes > 0;
    if !ready {
        return false;
    }
    let disposition = item.derive_disposition();
    disposition.is_cleanable()
        && disposition.cleanable_bytes == Some(bytes)
        && item.disposition == disposition
}

fn observation_only_for_routing(item: &ScanItem) -> bool {
    item.exists
        && item.unit.is_declared()
        && item.unit.kind.is_filesystem()
        && !item.lifecycle_provider_action
        && item.risk == RiskTier::Manual
        && item.cache_metadata.management_mode == CacheManagementMode::Advisory
        && item.cache_metadata.size_semantics == CacheSizeSemantics::Informational
        && item.size.allocated.is_some()
        && item.ownership.confidence == OwnershipConfidence::Declared
        && item.gate.is_open()
        && !item.owner_running
        && item.structured_state.is_none()
        && item.provider_restriction.is_none()
        && item.age.is_none()
        && item.stale.is_none()
        && item.overlaps.is_empty()
        && completely_observed(item)
        && item.disposition.eligibility == CleanupEligibility::Advisory
}

/// The relationship established by the filesystem for two scanned units.
/// `None` from the resolver callback means that textual identity is the only
/// available evidence; an explicit `Distinct` always wins over text folding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitRelationship {
    Distinct,
    /// Distinct hard-link entries share storage but retain separate operations.
    SharedStorage,
    /// The same location.
    Equivalent,
    /// The same location through two rules that disagree about what may be done
    /// with it. It is still one location, so its bytes are counted once, but
    /// neither rule's operation may authorize the other's: the surviving item
    /// states the conflict and is not cleanable.
    EquivalentConflict,
    /// One location inside another.
    Contained,
    /// A nested rule requires a different mutation authority, so the broader
    /// filesystem item is inventory only and must never become a fallback.
    AuthorityConflict,
}

/// Folds units that describe the same location into one accounting decision.
///
/// `overlapped` carries the discoveries that were dropped where they were
/// found, because the unit that already counted them had been seen. This pass
/// adds what only the whole result can see: a unit that *contains* a unit
/// reported by another rule.
///
/// The candidates are visited broadest-first with ties broken by identity, so
/// which unit keeps the bytes is a property of the units rather than of the
/// order the filesystem happened to answer in. Categories the resolution
/// touched state their totals again from the items they still retain.
///
/// Containment is folded only when the container is a complete observation. A
/// partial walk, a skipped entry, or an incomplete reason leaves the nested
/// observation as its own item because path containment is not proof that the
/// broader measurement included those bytes. A cleanup-authority conflict also
/// keeps both observations and blocks the broader item from generic cleanup.
pub fn resolve_unit_overlaps(
    categories: &mut [CategoryResult],
    overlapped: &[OverlappedDiscovery],
    identity: PathIdentity,
) -> OverlapReport {
    resolve_unit_overlaps_with(categories, overlapped, identity, |_, _| None)
}

pub fn resolve_unit_overlaps_with<F>(
    categories: &mut [CategoryResult],
    overlapped: &[OverlappedDiscovery],
    identity: PathIdentity,
    relationship: F,
) -> OverlapReport
where
    F: Fn(&ScanItem, &ScanItem) -> Option<UnitRelationship>,
{
    // A resolver that states no anchors may relate any two units, so every
    // retained unit is asked.
    resolution::resolve(
        categories,
        overlapped,
        identity,
        relationship,
        &mut index::EveryRetained,
    )
}

/// [`resolve_unit_overlaps_with`] for a resolver that states where its
/// relationships can come from (#493).
///
/// The verdicts are the same: a retained unit the candidate shares no location
/// key with — no path text, no anchor — is one the resolver would call
/// `Distinct`, and a `Distinct` answer changes nothing. Only the retained units
/// a candidate can reach are asked, in the same retention order, so a scan of
/// `n` units no longer asks `n²` relationship questions.
pub fn resolve_unit_overlaps_indexed<F, A>(
    categories: &mut [CategoryResult],
    overlapped: &[OverlappedDiscovery],
    identity: PathIdentity,
    relationship: F,
    anchors: &A,
) -> OverlapReport
where
    F: Fn(&ScanItem, &ScanItem) -> Option<UnitRelationship>,
    A: OverlapAnchors,
{
    resolution::resolve(
        categories,
        overlapped,
        identity,
        relationship,
        &mut index::ByLocation::new(anchors),
    )
}

/// The positions in `units` of those that are the same location as a broader
/// one, or inside it. A plan authorizes each location once, so these are left
/// to the broader unit.
///
/// Broader units are kept first, and each unit is compared only with the kept
/// ones it can reach through a path or an anchor, so a plan of `n` siblings
/// asks no question about another sibling.
pub fn units_inside_broader<F, A>(units: &[&ScanItem], relationship: F, anchors: &A) -> Vec<usize>
where
    F: Fn(&ScanItem, &ScanItem) -> UnitRelationship,
    A: OverlapAnchors,
{
    use index::ContainerLookup;

    let mut broadest_first: Vec<(CleanupUnitIdentity, usize)> = units
        .iter()
        .enumerate()
        .map(|(position, unit)| (unit.unit_identity(PathIdentity::CaseSensitive), position))
        .collect();
    broadest_first
        .sort_by_cached_key(|(key, position)| (key.components().count(), key.clone(), *position));
    let mut lookup = index::ByLocation::new(anchors);
    let mut kept: Vec<usize> = Vec::new();
    let mut reachable = Vec::new();
    let mut inside = Vec::new();
    for (key, position) in broadest_first {
        let unit = units[position];
        lookup.candidates(&key, unit, kept.len(), &mut reachable);
        let is_inside =
            reachable
                .iter()
                .any(|&outer| match relationship(unit, units[kept[outer]]) {
                    UnitRelationship::Equivalent
                    | UnitRelationship::EquivalentConflict
                    | UnitRelationship::Contained
                    | UnitRelationship::AuthorityConflict => true,
                    UnitRelationship::Distinct | UnitRelationship::SharedStorage => false,
                });
        if is_inside {
            inside.push(position);
        } else {
            lookup.retain(kept.len(), &key, unit);
            kept.push(position);
        }
    }
    inside
}

/// Lower values win when two rules name exactly the same unit. A rule that
/// owns a specialized operation (or owns no generic operation at all) must be
/// retained ahead of a filesystem rule, otherwise an accounting decision can
/// silently replace provider authority with path authority.
fn retention_priority(item: &ScanItem) -> u8 {
    if item.risk == crate::domain::RiskTier::Manual {
        return 0;
    }
    match item.unit.kind {
        CleanupUnitKind::ProviderAction | CleanupUnitKind::ContainerResource => 1,
        CleanupUnitKind::FixedPath
        | CleanupUnitKind::ChildNamespace
        | CleanupUnitKind::NamedSubtree => 2,
    }
}

fn completely_observed(item: &ScanItem) -> bool {
    item.quality == crate::domain::ObservationQuality::Fresh
        && item.skipped_entry_count == 0
        && item.incomplete_reason.is_none()
}

fn containment_authority_is_compatible(container: &ScanItem, nested: &ScanItem) -> bool {
    container.unit.kind.is_filesystem()
        && nested.unit.kind.is_filesystem()
        && container.risk != RiskTier::Manual
        && nested.risk != RiskTier::Manual
}

fn stricter_management_mode(
    left: CacheManagementMode,
    right: CacheManagementMode,
) -> CacheManagementMode {
    let rank = |mode| match mode {
        CacheManagementMode::Neati => 0,
        CacheManagementMode::ToolManaged => 1,
        CacheManagementMode::Advisory => 2,
    };
    if rank(right) > rank(left) {
        right
    } else {
        left
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::scan::{CleanupEligibility, CleanupUnit, FileSize, ScanItem};
    use crate::domain::{Category, ObservationQuality, RiskTier};

    const SENSITIVE: PathIdentity = PathIdentity::CaseSensitive;

    fn item(signature: &str, path: &str, bytes: u64, risk: RiskTier) -> ScanItem {
        ScanItem::mock(
            format!("{signature}:{path}"),
            signature,
            signature,
            Category::System,
            risk,
            path,
            FileSize::new(bytes, Some(bytes)),
            1,
        )
    }

    /// The same accounting the accumulator performs, so a fixture states the
    /// totals a scan would have produced before the resolution ran.
    fn category(items: Vec<ScanItem>) -> CategoryResult {
        let mut result = CategoryResult {
            category: Category::System,
            display_name: Category::System.display_name().to_string(),
            items,
            total_bytes: 0,
            cleanable_bytes: 0,
            safe_bytes: 0,
            rebuild_bytes: 0,
            manual_bytes: 0,
            quality: ObservationQuality::Fresh,
            skipped_entry_count: 0,
            incomplete_item_count: 0,
            eligibility: crate::domain::scan::EligibilitySummary::default(),
            suppressed_duplicate_count: 0,
            suppressed_duplicate_bytes: 0,
            suppressed_overlap_count: 0,
            suppressed_overlap_bytes: 0,
            ambiguous_overlap_count: 0,
            ambiguous_overlap_bytes: 0,
        };
        result.recompute_accounting();
        result
    }

    fn owner_and_observation() -> (ScanItem, ScanItem) {
        let path = "/Users/tester/.cache/gh";
        let mut observation = item("dev.observation", path, 1_000, RiskTier::Manual);
        observation.cache_metadata.management_mode = CacheManagementMode::Advisory;
        observation.cache_metadata.size_semantics = CacheSizeSemantics::Informational;
        observation.cache_metadata.provider = "GitHub CLI".into();
        observation.ownership = super::super::CleanupOwnership::declared("GitHub CLI");
        observation.rederive_disposition();
        let mut owner = item("dev.owner", path, 1_000, RiskTier::Rebuild);
        owner.unit.kind = CleanupUnitKind::ProviderAction;
        owner.lifecycle_provider_action = true;
        owner.requires_confirmation = true;
        owner.cache_metadata.management_mode = CacheManagementMode::ToolManaged;
        owner.cache_metadata.size_semantics = CacheSizeSemantics::ConservativeLowerBound;
        owner.cache_metadata.provider = "GitHub CLI".into();
        owner.ownership = observation.ownership.clone();
        owner.rederive_disposition();
        (owner, observation)
    }

    #[test]
    fn exact_observation_routing_preserves_the_complete_owner_action_and_counts_once() {
        let (owner, observation) = owner_and_observation();
        for items in [
            vec![owner.clone(), observation.clone()],
            vec![observation.clone(), owner.clone()],
        ] {
            let mut categories = vec![category(items)];
            assert_eq!(
                route_exact_observations_to_owners_with(&mut categories, |left, right| {
                    left.unit_identity(SENSITIVE) == right.unit_identity(SENSITIVE)
                }),
                1
            );
            resolve_unit_overlaps(&mut categories, &[], SENSITIVE);
            assert_eq!(categories[0].items.as_slice(), std::slice::from_ref(&owner));
            assert_eq!(categories[0].total_bytes, 1_000);
            assert_eq!(categories[0].cleanable_bytes, 1_000);
            assert_eq!(categories[0].suppressed_duplicate_count, 1);
            assert_eq!(categories[0].suppressed_duplicate_bytes, 1_000);
            assert_eq!(categories[0].ambiguous_overlap_bytes, 0);
        }
    }

    #[test]
    fn incomplete_busy_protected_or_unverified_facts_cannot_route_an_observation() {
        for boundary in [
            "partial owner",
            "partial observation",
            "missing owner",
            "blocked owner",
            "busy owner",
            "busy observation",
            "unknown amount",
            "unknown allocation",
            "uncovered bytes",
            "generic filesystem",
            "unverified provider",
            "different owner",
            "protected state",
            "closed gate",
            "existing overlap",
        ] {
            let (mut owner, mut observation) = owner_and_observation();
            match boundary {
                "partial owner" => owner.quality = crate::domain::ObservationQuality::Partial,
                "partial observation" => observation.skipped_entry_count = 1,
                "missing owner" => owner.exists = false,
                "blocked owner" => owner.quality = crate::domain::ObservationQuality::Unavailable,
                "busy owner" => owner.owner_running = true,
                "busy observation" => observation.owner_running = true,
                "unknown amount" => {
                    owner.cache_metadata.size_semantics = CacheSizeSemantics::Informational
                }
                "unknown allocation" => owner.size.allocated = None,
                "uncovered bytes" => owner.size = FileSize::new(500, Some(500)),
                "generic filesystem" => owner.unit.kind = CleanupUnitKind::FixedPath,
                "unverified provider" => owner.lifecycle_provider_action = false,
                "different owner" => {
                    owner.ownership = super::super::CleanupOwnership::declared("Other tool")
                }
                "protected state" => {
                    observation.structured_state =
                        Some(crate::domain::cleanup::StructuredStateKind::Credential)
                }
                "closed gate" => owner.gate = EligibilityGate::IntensiveCleanupDisabled,
                "existing overlap" => owner.overlaps.push(CleanupOverlap::of(&observation)),
                _ => unreachable!(),
            }
            owner.rederive_disposition();
            observation.rederive_disposition();
            let mut categories = vec![category(vec![owner, observation])];
            let original = categories[0].items.clone();
            assert_eq!(
                route_exact_observations_to_owners_with(&mut categories, |_, _| true),
                0,
                "{boundary}"
            );
            assert_eq!(categories[0].items, original, "{boundary}");
            assert_eq!(
                categories[0].total_bytes,
                original.iter().map(ScanItem::observed_bytes).sum::<u64>()
            );
            assert_eq!(categories[0].suppressed_duplicate_count, 0, "{boundary}");
        }
    }

    #[test]
    fn a_riskier_generic_filesystem_rule_cannot_override_an_advisory_namespace() {
        let (mut generic, observation) = owner_and_observation();
        generic.unit.kind = CleanupUnitKind::FixedPath;
        generic.lifecycle_provider_action = false;
        generic.requires_confirmation = false;
        generic.cache_metadata.management_mode = CacheManagementMode::Neati;
        generic.rederive_disposition();
        let mut categories = vec![category(vec![generic, observation.clone()])];
        assert_eq!(
            route_exact_observations_to_owners_with(&mut categories, |_, _| true),
            0
        );
        resolve_unit_overlaps(&mut categories, &[], SENSITIVE);
        assert_eq!(categories[0].items.len(), 1);
        assert_eq!(
            categories[0].items[0].signature_id,
            observation.signature_id
        );
        assert_eq!(categories[0].cleanable_bytes, 0);
        assert!(!categories[0].items[0].is_selected);
    }

    #[test]
    fn distinct_entries_and_competing_owner_actions_are_not_routed() {
        let (owner, observation) = owner_and_observation();
        let mut distinct = vec![category(vec![owner.clone(), observation.clone()])];
        assert_eq!(
            route_exact_observations_to_owners_with(&mut distinct, |_, _| false),
            0
        );
        assert_eq!(distinct[0].items.len(), 2);
        let mut competing = owner.clone();
        competing.id = "other-operation".into();
        competing.signature_id = "dev.other_owner".into();
        let mut ambiguous = vec![category(vec![owner, competing, observation])];
        assert_eq!(
            route_exact_observations_to_owners_with(&mut ambiguous, |_, _| true),
            0
        );
        assert_eq!(ambiguous[0].items.len(), 3);
        assert_eq!(ambiguous[0].suppressed_duplicate_count, 0);
    }

    #[test]
    fn a_contained_unit_is_counted_by_its_container() {
        let parent = item(
            "system.parent",
            "/Users/tester/Library/Cache",
            1_000,
            RiskTier::Safe,
        );
        let child = item(
            "system.child",
            "/Users/tester/Library/Cache/nested",
            400,
            RiskTier::Safe,
        );
        let mut categories = vec![category(vec![parent, child])];
        assert_eq!(categories[0].total_bytes, 1_400);

        let report = resolve_unit_overlaps(&mut categories, &[], SENSITIVE);

        assert_eq!(report.suppressed_count, 1);
        assert_eq!(report.suppressed_bytes, 400);
        assert_eq!(categories[0].items.len(), 1);
        assert_eq!(
            categories[0].total_bytes, 1_000,
            "the bytes are counted once"
        );
        assert_eq!(categories[0].suppressed_overlap_count, 1);
        assert_eq!(categories[0].suppressed_overlap_bytes, 400);
        let overlaps = &categories[0].items[0].overlaps;
        assert_eq!(overlaps.len(), 1);
        assert_eq!(overlaps[0].signature_id, "system.child");
        assert_eq!(overlaps[0].unit_path, "/Users/tester/Library/Cache/nested");
        assert_eq!(overlaps[0].observed_bytes, 400);
    }

    /// Which unit keeps the bytes cannot depend on which rule the scan happened
    /// to visit first.
    #[test]
    fn the_broader_unit_keeps_the_bytes_whichever_is_discovered_first() {
        let parent = item(
            "system.parent",
            "/Users/tester/Library/Cache",
            1_000,
            RiskTier::Safe,
        );
        let child = item(
            "system.child",
            "/Users/tester/Library/Cache/nested",
            400,
            RiskTier::Safe,
        );

        let mut forward = vec![category(vec![parent.clone(), child.clone()])];
        let mut backward = vec![category(vec![child, parent.clone()])];
        let forward_report = resolve_unit_overlaps(&mut forward, &[], SENSITIVE);
        let backward_report = resolve_unit_overlaps(&mut backward, &[], SENSITIVE);

        assert_eq!(forward_report, backward_report);
        assert_eq!(forward[0].total_bytes, backward[0].total_bytes);
        assert_eq!(forward[0].items.len(), 1);
        assert_eq!(backward[0].items.len(), 1);
        assert_eq!(forward[0].items[0].path, parent.path);
        assert_eq!(backward[0].items[0].path, parent.path);
        assert_eq!(forward[0].items[0].overlaps, backward[0].items[0].overlaps);
    }

    /// A second rule can never make a location more deletable than the first:
    /// the surviving unit states the stricter verdict, and a selection the new
    /// verdict no longer supports is dropped.
    #[test]
    fn the_strictest_rule_decides_the_surviving_unit() {
        let parent = item(
            "system.parent",
            "/Users/tester/Library/Cache",
            1_000,
            RiskTier::Safe,
        );
        assert_eq!(
            parent.disposition.eligibility,
            CleanupEligibility::AutoCleanable
        );
        assert!(parent.is_selected);

        let child = item(
            "system.child",
            "/Users/tester/Library/Cache/nested",
            400,
            RiskTier::Rebuild,
        );
        let mut categories = vec![category(vec![parent, child])];
        resolve_unit_overlaps(&mut categories, &[], SENSITIVE);

        let surviving = &categories[0].items[0];
        assert_eq!(
            surviving.disposition.eligibility,
            CleanupEligibility::AutoCleanable
        );
        assert!(surviving.is_pre_selectable());
        assert_eq!(surviving.cleanable_bytes(), 1_000);
        assert!(surviving
            .disposition
            .reason
            .as_deref()
            .is_some_and(|reason| reason.contains("system.child")));
        assert_eq!(categories[0].cleanable_bytes, 1_000);
        assert_eq!(
            surviving.risk,
            RiskTier::Rebuild,
            "the retained item exposes the effective risk, not only the folded eligibility"
        );
        assert_eq!(categories[0].safe_bytes, 0);
        assert_eq!(categories[0].rebuild_bytes, 1_000);
    }

    #[test]
    fn a_provider_authority_survives_an_exact_filesystem_overlap_in_either_order() {
        let filesystem = item(
            "system.filesystem",
            "/Users/tester/Library/Cache",
            1_000,
            RiskTier::Safe,
        );
        let mut provider = item(
            "system.provider",
            "/Users/tester/Library/Cache",
            1_000,
            RiskTier::Rebuild,
        );
        provider.unit.kind = crate::domain::scan::CleanupUnitKind::ProviderAction;

        for items in [
            vec![filesystem.clone(), provider.clone()],
            vec![provider.clone(), filesystem.clone()],
        ] {
            let mut categories = vec![category(items)];
            resolve_unit_overlaps(&mut categories, &[], SENSITIVE);

            assert_eq!(categories[0].items.len(), 1);
            let surviving = &categories[0].items[0];
            assert_eq!(surviving.signature_id, "system.provider");
            assert_eq!(
                surviving.unit.kind,
                crate::domain::scan::CleanupUnitKind::ProviderAction
            );
            assert_eq!(surviving.overlaps[0].signature_id, "system.filesystem");
        }
    }

    #[test]
    fn an_incomplete_container_does_not_suppress_a_complete_child_observation() {
        let mut parent = item(
            "system.parent",
            "/Users/tester/Library/Cache",
            600,
            RiskTier::Safe,
        );
        parent.quality = ObservationQuality::Partial;
        parent.skipped_entry_count = 1;
        parent.incomplete_reason = Some("one subtree was not observed".into());
        parent.rederive_disposition();
        let child = item(
            "system.child",
            "/Users/tester/Library/Cache/nested",
            400,
            RiskTier::Safe,
        );
        let mut categories = vec![category(vec![parent, child])];

        let report = resolve_unit_overlaps(&mut categories, &[], SENSITIVE);

        assert_eq!(report.suppressed_count, 0, "nothing was folded");
        assert_eq!(
            report.ambiguous_count, 1,
            "the containment is stated, not folded"
        );
        assert_eq!(
            report.ambiguous_bytes, 400,
            "the nested bytes may already be inside the container's measurement"
        );
        assert_eq!(categories[0].items.len(), 2);
        assert_eq!(categories[0].total_bytes, 1_000);
        assert_eq!(categories[0].ambiguous_overlap_count, 1);
        assert_eq!(categories[0].ambiguous_overlap_bytes, 400);

        let parent = categories[0]
            .items
            .iter()
            .find(|item| item.path == "/Users/tester/Library/Cache")
            .expect("the incomplete container remains visible");
        assert_eq!(
            parent.disposition.eligibility,
            CleanupEligibility::Blocked,
            "an unresolved observed overlap cannot leave the broader target independently cleanable"
        );
        assert_eq!(
            categories[0].cleanable_bytes, 400,
            "the ambiguous parent and child cannot both contribute reclaimable bytes"
        );
    }

    #[test]
    fn a_gated_nested_rule_does_not_block_an_active_incomplete_container() {
        let mut parent = item(
            "system.parent",
            "/Users/tester/Library/Cache",
            600,
            RiskTier::Safe,
        );
        parent.quality = ObservationQuality::Partial;
        parent.skipped_entry_count = 1;
        parent.incomplete_reason = Some("one subtree was not observed".into());
        parent.rederive_disposition();

        let mut child = item(
            "system.child",
            "/Users/tester/Library/Cache/nested",
            400,
            RiskTier::Safe,
        );
        child.gate = crate::domain::scan::EligibilityGate::IntensiveCleanupDisabled;
        child.rederive_disposition();

        let mut categories = vec![category(vec![parent, child])];
        resolve_unit_overlaps(&mut categories, &[], SENSITIVE);

        let parent = categories[0]
            .items
            .iter()
            .find(|item| item.path == "/Users/tester/Library/Cache")
            .expect("the parent remains visible");
        assert_eq!(
            parent.disposition.eligibility,
            CleanupEligibility::Reviewable,
            "a gated nested observation is provenance/accounting only and cannot withhold the active rule"
        );
    }

    #[test]
    fn a_filesystem_container_does_not_absorb_a_nested_provider_authority() {
        let filesystem = item(
            "system.filesystem",
            "/Users/tester/Library/Cache",
            1_000,
            RiskTier::Safe,
        );
        let mut provider = item(
            "system.provider",
            "/Users/tester/Library/Cache/provider",
            400,
            RiskTier::Rebuild,
        );
        provider.unit.kind = CleanupUnitKind::ProviderAction;
        let mut categories = vec![category(vec![filesystem, provider])];

        let report = resolve_unit_overlaps(&mut categories, &[], SENSITIVE);

        assert_eq!(report.suppressed_count, 0);
        assert_eq!(
            report.ambiguous_bytes, 400,
            "the pair is stated as possibly shared bytes"
        );
        assert_eq!(categories[0].items.len(), 2);
        assert!(categories[0]
            .items
            .iter()
            .any(|item| item.unit.kind == CleanupUnitKind::ProviderAction));
    }

    /// A rule that refuses the location entirely carries to the container, so a
    /// broader rule cannot delete a store another rule protects.
    #[test]
    fn a_blocked_rule_withholds_the_container_from_cleanup() {
        let parent = item(
            "system.parent",
            "/Users/tester/Library/Cache",
            1_000,
            RiskTier::Safe,
        );
        let child = item(
            "system.child",
            "/Users/tester/Library/Cache/nested",
            400,
            RiskTier::Manual,
        );
        assert_eq!(
            child.disposition.eligibility,
            CleanupEligibility::Blocked,
            "a manual rule is not cleanable generically"
        );

        let mut categories = vec![category(vec![parent, child])];
        resolve_unit_overlaps(&mut categories, &[], SENSITIVE);

        let surviving = &categories[0].items[0];
        assert_eq!(
            surviving.disposition.eligibility,
            CleanupEligibility::Blocked
        );
        assert_eq!(surviving.cleanable_bytes(), 0);
        assert!(!surviving.is_selected);
        assert_eq!(categories[0].cleanable_bytes, 0);
        assert_eq!(categories[0].items.len(), 2);
        assert_eq!(categories[0].total_bytes, 1_400);
        assert!(surviving
            .overlaps
            .iter()
            .any(|overlap| overlap.authority_conflict));
    }

    /// A duplicate that was dropped where it was found still names the rule that
    /// did not count the bytes, and its verdict still applies.
    #[test]
    fn a_duplicate_discovery_becomes_provenance() {
        let retained = item(
            "system.first",
            "/Users/tester/Library/Cache",
            1_000,
            RiskTier::Safe,
        );
        let duplicate = item(
            "system.second",
            "/Users/tester/Library/Cache",
            1_000,
            RiskTier::Rebuild,
        );
        let mut categories = vec![category(vec![retained.clone()])];
        let overlapped = vec![OverlappedDiscovery {
            retained: retained.unit_identity(SENSITIVE),
            overlap: CleanupOverlap::of(&duplicate),
        }];

        let report = resolve_unit_overlaps(&mut categories, &overlapped, SENSITIVE);

        assert_eq!(
            report,
            OverlapReport::default(),
            "the discovery was already counted"
        );
        assert_eq!(categories[0].total_bytes, 1_000);
        let surviving = &categories[0].items[0];
        assert_eq!(surviving.overlaps.len(), 1);
        assert_eq!(surviving.overlaps[0].signature_id, "system.second");
        assert_eq!(surviving.risk, RiskTier::Rebuild);
        assert_eq!(
            surviving.disposition.eligibility,
            CleanupEligibility::AutoCleanable
        );
    }

    #[test]
    fn duplicate_discoveries_resolve_each_retained_identity_once() {
        let first = item("first", "/Users/tester/Library/Alpha", 100, RiskTier::Safe);
        let second = item("second", "/Users/tester/Library/Beta", 200, RiskTier::Safe);
        let mut categories = vec![
            category(vec![first.clone()]),
            category(vec![second.clone()]),
        ];
        let folded = PathIdentity::CaseInsensitive;
        let overlapped = vec![
            OverlappedDiscovery {
                retained: first.unit_identity(folded),
                overlap: CleanupOverlap::of(&item(
                    "first.duplicate",
                    "/users/tester/library/alpha",
                    100,
                    RiskTier::Rebuild,
                )),
            },
            OverlappedDiscovery {
                retained: second.unit_identity(folded),
                overlap: CleanupOverlap::of(&item(
                    "second.duplicate",
                    "/users/tester/library/beta",
                    200,
                    RiskTier::Manual,
                )),
            },
        ];

        resolve_unit_overlaps(&mut categories, &overlapped, folded);

        assert_eq!(
            categories[0].items[0].overlaps[0].signature_id,
            "first.duplicate"
        );
        assert_eq!(categories[0].items[0].risk, RiskTier::Rebuild);
        assert_eq!(
            categories[1].items[0].overlaps[0].signature_id,
            "second.duplicate"
        );
        assert_eq!(categories[1].items[0].risk, RiskTier::Manual);
    }

    /// Provenance is not lost when a unit is itself contained by a broader one.
    #[test]
    fn provenance_survives_more_than_one_level() {
        let root = item("system.root", "/Users/tester/Cache", 2_000, RiskTier::Safe);
        let middle = item(
            "system.middle",
            "/Users/tester/Cache/middle",
            800,
            RiskTier::Safe,
        );
        let leaf = item(
            "system.leaf",
            "/Users/tester/Cache/middle/leaf",
            200,
            RiskTier::Rebuild,
        );

        let mut categories = vec![category(vec![leaf.clone(), middle, root])];
        let report = resolve_unit_overlaps(&mut categories, &[], SENSITIVE);

        assert_eq!(categories[0].items.len(), 1);
        assert_eq!(categories[0].total_bytes, 2_000);
        assert_eq!(
            report.suppressed_count, 2,
            "both rules that lost their own item are counted"
        );
        assert_eq!(
            report.suppressed_bytes, 800,
            "the bytes are stated once, by the outermost unit that was folded"
        );
        assert_eq!(categories[0].suppressed_overlap_bytes, 800);
        let surviving = &categories[0].items[0];
        let signatures: Vec<&str> = surviving
            .overlaps
            .iter()
            .map(|overlap| overlap.signature_id.as_str())
            .collect();
        assert!(signatures.contains(&"system.middle"));
        assert!(
            signatures.contains(&"system.leaf"),
            "the rule that protected the leaf still reaches the unit that kept the bytes: {signatures:?}"
        );
        assert_eq!(
            surviving.disposition.eligibility,
            CleanupEligibility::AutoCleanable
        );
    }

    /// A unit that names no path is not a unit: it neither suppresses another
    /// nor is suppressed by one.
    #[test]
    fn an_undeclared_unit_is_never_resolved() {
        let mut undeclared = item(
            "system.undeclared",
            "/Users/tester/Cache",
            100,
            RiskTier::Safe,
        );
        undeclared.unit = CleanupUnit::default();
        let declared = item(
            "system.declared",
            "/Users/tester/Cache",
            1_000,
            RiskTier::Safe,
        );

        let mut categories = vec![category(vec![undeclared, declared])];
        let report = resolve_unit_overlaps(&mut categories, &[], SENSITIVE);

        assert_eq!(report, OverlapReport::default());
        assert_eq!(categories[0].items.len(), 2);
        assert_eq!(categories[0].total_bytes, 1_100);
    }

    /// Case folding is the stated filesystem's property, not the platform's.
    #[test]
    fn case_variant_spellings_are_one_unit_on_a_folding_filesystem() {
        let stored = item(
            "system.stored",
            r"C:\Users\tester\Cache",
            1_000,
            RiskTier::Safe,
        );
        let alias = item(
            "system.alias",
            r"c:\users\tester\cache",
            1_000,
            RiskTier::Safe,
        );

        let mut folding = vec![category(vec![stored.clone(), alias.clone()])];
        let report = resolve_unit_overlaps(&mut folding, &[], PathIdentity::CaseInsensitive);
        assert_eq!(report, OverlapReport::default());
        assert_eq!(folding[0].items.len(), 1);
        assert_eq!(folding[0].total_bytes, 1_000);
        assert_eq!(folding[0].suppressed_duplicate_count, 1);

        let mut sensitive = vec![category(vec![stored, alias])];
        let report = resolve_unit_overlaps(&mut sensitive, &[], PathIdentity::CaseSensitive);
        assert_eq!(report, OverlapReport::default());
        assert_eq!(sensitive[0].items.len(), 2);
        assert_eq!(sensitive[0].total_bytes, 2_000);
    }

    #[test]
    fn stable_identity_can_keep_case_variants_distinct_on_a_folding_platform_default() {
        let upper = item("system.upper", r"C:\work\Cache", 1_000, RiskTier::Safe);
        let lower = item("system.lower", r"C:\work\cache", 2_000, RiskTier::Safe);
        let mut categories = vec![category(vec![upper, lower])];

        let report = resolve_unit_overlaps_with(
            &mut categories,
            &[],
            PathIdentity::CaseInsensitive,
            |_, _| Some(UnitRelationship::Distinct),
        );

        assert_eq!(report, OverlapReport::default());
        assert_eq!(categories[0].items.len(), 2);
        assert_eq!(categories[0].total_bytes, 3_000);
    }

    #[test]
    fn stable_ancestor_identity_can_find_containment_across_case_variants() {
        let parent = item(
            "system.parent",
            "/Volumes/Data/Cache",
            1_000,
            RiskTier::Safe,
        );
        let child = item(
            "system.child",
            "/volumes/data/cache/nested",
            400,
            RiskTier::Safe,
        );
        let mut categories = vec![category(vec![parent, child])];

        let report = resolve_unit_overlaps_with(
            &mut categories,
            &[],
            PathIdentity::CaseSensitive,
            |candidate, outer| {
                (candidate.signature_id == "system.child" && outer.signature_id == "system.parent")
                    .then_some(UnitRelationship::Contained)
            },
        );

        assert_eq!(report.suppressed_count, 1);
        assert_eq!(categories[0].items.len(), 1);
        assert_eq!(categories[0].total_bytes, 1_000);
    }
}
