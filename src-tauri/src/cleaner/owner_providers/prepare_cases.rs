//! What every reviewed provider's `prepare` answers for one selection (#557).
//!
//! Each provider's own test module supplies a store and its wording, and this
//! table runs the same cases through its public `prepare`: a selection that
//! matches, one whose bytes or path no longer match, and one that is refused
//! beside another that is not. The provider-specific cases — a unit that is
//! not ready, an identity that is gone — stay with the provider, because each
//! store reaches them differently.

use super::OwnerScopedProvider;
use crate::models::{
    CleanFailureReason, OwnerProviderRefusal, OwnerProviderSelection, OwnerUnitObservation,
    ProviderStatus,
};
use neati_core::domain::cleanup::{
    DeletionDisposition, OwnerProviderAuthorization, OwnerUnitRefusal, RunningProcessPolicy,
};
use neati_platform::PlatformEnvironment;
use std::path::Path;

/// Whether the provider also matches the unit key in the selection's item id.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ItemIdRule {
    /// The item id must end with the unit's key.
    EndsWithUnitKey,
    /// The item id is carried through and never compared.
    /// Every provider with this rule is macOS-only.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    NotCompared,
}

/// One provider's store and what it must say about it.
pub(super) struct PrepareCases<'a> {
    pub provider: &'a dyn OwnerScopedProvider,
    pub environment: &'a PlatformEnvironment,
    pub guard: &'a RunningProcessPolicy,
    /// A ready unit, exactly as the provider's scan reported it.
    pub unit: &'a OwnerUnitObservation,
    pub root: &'a Path,
    pub item_ids: ItemIdRule,
    pub requires_confirmation: bool,
    /// The refusal of a selection that no longer matches a ready unit.
    pub changed: &'a str,
    /// The refusal of a run in which nothing is left to authorize.
    pub none_left: &'a str,
}

/// The selection a scan of `unit` produces.
pub(super) fn selection_of(unit: &OwnerUnitObservation) -> OwnerProviderSelection {
    OwnerProviderSelection {
        item_id: format!("item.{}", unit.unit_key),
        name: "Reviewed unit".into(),
        path: unit.path.clone(),
        expected_bytes: unit.allocated_bytes,
    }
}

/// The refusal a provider records for `selection`.
pub(super) fn refusal_of(selection: &OwnerProviderSelection, detail: &str) -> OwnerUnitRefusal {
    OwnerUnitRefusal {
        item_id: selection.item_id.clone(),
        item_name: selection.name.clone(),
        status: ProviderStatus::Blocked,
        reason: CleanFailureReason::ProviderRefused,
        detail: detail.into(),
    }
}

/// Asserts that `selection` was the only one, and was refused with `detail`.
pub(super) fn assert_only_selection_refused(
    case: &str,
    result: Result<OwnerProviderAuthorization, OwnerProviderRefusal>,
    selection: &OwnerProviderSelection,
    detail: &str,
    none_left: &str,
) {
    assert_eq!(
        result,
        Err(OwnerProviderRefusal {
            status: ProviderStatus::Blocked,
            detail: none_left.into(),
            refusals: vec![refusal_of(selection, detail)],
        }),
        "{case}"
    );
}

impl PrepareCases<'_> {
    pub(super) fn run(&self) {
        self.matching_selection_is_authorized();
        self.changed_selections_are_refused();
        self.item_id_rule_is_the_providers_own();
        self.a_refusal_beside_an_authorized_unit_is_kept();
        self.an_empty_selection_authorizes_nothing();
    }

    fn prepare(
        &self,
        selections: &[OwnerProviderSelection],
    ) -> Result<OwnerProviderAuthorization, OwnerProviderRefusal> {
        self.provider
            .prepare(self.environment, self.guard, selections)
    }

    /// Asserts every field of the plan except the captured identity, which is
    /// compared with a capture of the same path.
    fn assert_authorizes(
        &self,
        plan: &OwnerProviderAuthorization,
        selection: &OwnerProviderSelection,
        refusals: &[OwnerUnitRefusal],
    ) {
        assert_eq!(
            plan.deletion_disposition,
            DeletionDisposition::PermanentDelete
        );
        assert_eq!(plan.signature_id, "");
        assert_eq!(plan.provider_id, self.provider.id());
        assert_eq!(plan.risk, crate::models::RiskTier::Rebuild);
        assert_eq!(&plan.process_guard, self.guard);
        assert_eq!(plan.requires_confirmation, self.requires_confirmation);
        assert_eq!(plan.refusals, refusals);
        assert_eq!(plan.units.len(), 1);
        let unit = &plan.units[0];
        assert_eq!(unit.item_id, selection.item_id);
        assert_eq!(unit.unit_key, self.unit.unit_key);
        assert_eq!(unit.name, selection.name);
        assert_eq!(unit.root, self.root);
        assert_eq!(unit.path, self.unit.path);
        assert_eq!(unit.expected_bytes, self.unit.allocated_bytes);
        assert_eq!(unit.entry_count, self.unit.entry_count);
        assert_eq!(
            Some(&unit.identity),
            crate::safety::ToctouGuard::capture(&self.unit.path).as_ref()
        );
    }

    fn matching_selection_is_authorized(&self) {
        let selection = selection_of(self.unit);
        let plan = self
            .prepare(std::slice::from_ref(&selection))
            .expect("the scanned unit is still eligible");
        self.assert_authorizes(&plan, &selection, &[]);
    }

    fn changed_selections_are_refused(&self) {
        let valid = selection_of(self.unit);
        let cases = [
            (
                "more bytes",
                OwnerProviderSelection {
                    expected_bytes: valid.expected_bytes + 1,
                    ..valid.clone()
                },
            ),
            (
                "fewer bytes",
                OwnerProviderSelection {
                    expected_bytes: valid.expected_bytes - 1,
                    ..valid.clone()
                },
            ),
            (
                "another path",
                OwnerProviderSelection {
                    path: self.unit.path.with_file_name("another"),
                    ..valid.clone()
                },
            ),
            (
                "the parent path",
                OwnerProviderSelection {
                    path: self.unit.path.parent().expect("parent").to_path_buf(),
                    ..valid
                },
            ),
        ];
        for (case, selection) in cases {
            assert_only_selection_refused(
                case,
                self.prepare(std::slice::from_ref(&selection)),
                &selection,
                self.changed,
                self.none_left,
            );
        }
    }

    fn item_id_rule_is_the_providers_own(&self) {
        let selection = OwnerProviderSelection {
            item_id: "an id without the key".into(),
            ..selection_of(self.unit)
        };
        let result = self.prepare(std::slice::from_ref(&selection));
        match self.item_ids {
            ItemIdRule::EndsWithUnitKey => assert_only_selection_refused(
                "another item id",
                result,
                &selection,
                self.changed,
                self.none_left,
            ),
            ItemIdRule::NotCompared => self.assert_authorizes(
                &result.expect("the item id is not compared"),
                &selection,
                &[],
            ),
        }
    }

    fn a_refusal_beside_an_authorized_unit_is_kept(&self) {
        let valid = selection_of(self.unit);
        let changed = OwnerProviderSelection {
            expected_bytes: valid.expected_bytes + 1,
            name: "Changed unit".into(),
            ..valid.clone()
        };
        let plan = self
            .prepare(&[changed.clone(), valid.clone()])
            .expect("one selection is still eligible");
        self.assert_authorizes(&plan, &valid, &[refusal_of(&changed, self.changed)]);
    }

    fn an_empty_selection_authorizes_nothing(&self) {
        assert_eq!(
            self.prepare(&[]),
            Err(OwnerProviderRefusal {
                status: ProviderStatus::Blocked,
                detail: self.none_left.into(),
                refusals: Vec::new(),
            })
        );
    }
}
