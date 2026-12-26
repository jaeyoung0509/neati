//! Matching a selection against a store a provider has just re-read (#557).
//!
//! These functions read no store and decide no eligibility. The provider reads
//! its store afresh, states its own match predicate and resolves its own root;
//! what is shared is the order of the checks and how a refusal is recorded.
//! Nothing here authorizes execution, which verifies every unit again.

use super::{plan_unit, OwnerScopedProvider};
use crate::models::{
    CleanFailureReason, OwnerProviderRefusal, OwnerProviderSelection, OwnerStoreObservation,
    OwnerUnitObservation, ProviderStatus, RiskTier,
};
use crate::safety::ToctouGuard;
use neati_core::domain::cleanup::{
    OwnerProviderAuthorization, OwnerUnitRefusal, RunningProcessPolicy,
};
use std::path::PathBuf;

/// What a provider says when it refuses, in its own words.
pub(super) struct PrepareWording {
    /// No ready unit matches the selection any more.
    pub changed: &'static str,
    /// The matching unit's filesystem identity could not be captured.
    pub identity: &'static str,
    /// Every selection was refused.
    pub none_left: &'static str,
}

/// The observation, or the refusal of a store that is not ready.
pub(super) fn require_ready(
    observation: OwnerStoreObservation,
    unavailable: &str,
) -> Result<OwnerStoreObservation, OwnerProviderRefusal> {
    if observation.status.is_ready() {
        return Ok(observation);
    }
    Err(OwnerProviderRefusal::new(
        observation.status,
        observation
            .detail
            .unwrap_or_else(|| unavailable.to_string()),
    ))
}

/// Whether the selection's item id is the one a scan gives this unit: the
/// signature id, a dot and the unit's key (#562). No provider states this rule
/// itself, so none can leave it out.
fn names_unit(selection: &OwnerProviderSelection, unit: &OwnerUnitObservation) -> bool {
    selection
        .item_id
        .strip_suffix(unit.unit_key.as_str())
        .is_some_and(|prefix| prefix.ends_with('.'))
}

/// Authorizes each selection that names a unit of the fresh observation by its
/// key and `matches` it, whose identity can be captured now and whose root `root_of` resolves.
///
/// A selection that fails is refused by name and the rest are still tried; a
/// plan that would authorize nothing is refused as a whole. `root_of` runs
/// after the identity is captured and answers with the refusal's detail when
/// the unit has no authorizing root.
pub(super) fn authorize_selections(
    provider: &dyn OwnerScopedProvider,
    guard: &RunningProcessPolicy,
    units: &[OwnerUnitObservation],
    selections: &[OwnerProviderSelection],
    matches: impl Fn(&OwnerUnitObservation, &OwnerProviderSelection) -> bool,
    root_of: impl Fn(&OwnerUnitObservation) -> Result<PathBuf, &'static str>,
    wording: PrepareWording,
) -> Result<OwnerProviderAuthorization, OwnerProviderRefusal> {
    let mut plan = OwnerProviderAuthorization {
        deletion_disposition: provider.deletion_disposition(),
        signature_id: String::new(),
        provider_id: provider.id().to_string(),
        risk: RiskTier::Rebuild,
        units: Vec::new(),
        refusals: Vec::new(),
        process_guard: guard.clone(),
        requires_confirmation: provider.requires_confirmation(),
    };
    for selection in selections {
        let authorized = units
            .iter()
            .find(|unit| names_unit(selection, unit) && matches(unit, selection))
            .ok_or(wording.changed)
            .and_then(|unit| {
                let identity = ToctouGuard::capture(&unit.path).ok_or(wording.identity)?;
                let root = root_of(unit)?;
                Ok(plan_unit(
                    &selection.item_id,
                    &selection.name,
                    &root,
                    unit,
                    identity,
                ))
            });
        match authorized {
            Ok(unit) => plan.units.push(unit),
            Err(detail) => plan.refusals.push(OwnerUnitRefusal {
                item_id: selection.item_id.clone(),
                item_name: selection.name.clone(),
                status: ProviderStatus::Blocked,
                reason: CleanFailureReason::ProviderRefused,
                detail: detail.to_string(),
            }),
        }
    }
    if plan.units.is_empty() {
        return Err(OwnerProviderRefusal::for_selections(
            ProviderStatus::Blocked,
            wording.none_left,
            plan.refusals,
        ));
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::super::prepare_cases::{refusal_of, selection_of};
    use super::*;
    use crate::models::PlatformKind;
    use neati_core::domain::cleanup::OwnerProviderExecution;
    use neati_platform::PlatformEnvironment;

    struct Named;
    impl OwnerScopedProvider for Named {
        fn id(&self) -> &'static str {
            "test.named"
        }
        fn platforms(&self) -> &'static [PlatformKind] {
            &[]
        }
        fn consequence(&self) -> &'static str {
            ""
        }
        fn requires_confirmation(&self) -> bool {
            true
        }
        fn scan(&self, _: &PlatformEnvironment, _: &RunningProcessPolicy) -> OwnerStoreObservation {
            unreachable!("preparation must not read the store through the helper")
        }
        fn prepare(
            &self,
            _: &PlatformEnvironment,
            _: &RunningProcessPolicy,
            _: &[OwnerProviderSelection],
        ) -> Result<OwnerProviderAuthorization, OwnerProviderRefusal> {
            unreachable!("the provider calls the helper, not the reverse")
        }
        fn execute(
            &self,
            _: &PlatformEnvironment,
            _: &OwnerProviderAuthorization,
        ) -> OwnerProviderExecution {
            unreachable!("preparation must not execute")
        }
    }

    /// Only the browser provider can refuse a root, and not through its own
    /// store: a unit it enumerated lies where its key says. This covers the
    /// order and the refusal that its tests cannot reach.
    #[test]
    fn the_root_is_resolved_after_the_identity_and_its_refusal_is_kept() {
        let temp = tempfile::tempdir().unwrap();
        let present = temp.path().join("present");
        std::fs::write(&present, b"unit").unwrap();
        let gone = temp.path().join("gone");
        let units = [
            OwnerUnitObservation::ready("present", present.clone(), 4, 4, 1),
            OwnerUnitObservation::ready("gone", gone, 4, 4, 1),
        ];
        let selections = [selection_of(&units[0]), selection_of(&units[1])];
        let asked = std::cell::RefCell::new(Vec::new());
        let result = authorize_selections(
            &Named,
            &RunningProcessPolicy::none(),
            &units,
            &selections,
            |unit, selection| unit.path == selection.path,
            |unit| {
                asked.borrow_mut().push(unit.path.clone());
                Err("no root")
            },
            PrepareWording {
                changed: "changed",
                identity: "no identity",
                none_left: "none left",
            },
        );
        assert_eq!(
            result,
            Err(OwnerProviderRefusal {
                status: ProviderStatus::Blocked,
                detail: "none left".into(),
                refusals: vec![
                    refusal_of(&selections[0], "no root"),
                    refusal_of(&selections[1], "no identity"),
                ],
            })
        );
        assert_eq!(*asked.borrow(), [present]);
    }

    #[test]
    fn a_store_that_is_not_ready_keeps_its_own_detail_or_the_providers_fallback() {
        let mut refused = OwnerStoreObservation::refused(ProviderStatus::Unsupported, None, "why");
        assert_eq!(
            require_ready(refused.clone(), "unavailable"),
            Err(OwnerProviderRefusal::new(
                ProviderStatus::Unsupported,
                "why"
            ))
        );
        refused.detail = None;
        assert_eq!(
            require_ready(refused, "unavailable"),
            Err(OwnerProviderRefusal::new(
                ProviderStatus::Unsupported,
                "unavailable"
            ))
        );
    }
}
