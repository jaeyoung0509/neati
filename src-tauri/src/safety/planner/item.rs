//! What planning decides about one selected item.
//!
//! The checks run in one order and each answers for itself: an item whose scan
//! no longer agrees with the catalog refuses the whole plan, and an item a
//! current policy will not authorize leaves the plan with the reason a person
//! is shown.

use super::*;
use crate::models::CleanupIdentity;
use neati_core::domain::cleanup::{RunningProcessPolicy, RunningProcessProbe};
use std::path::Path;

/// The outcome of one selected item's checks.
pub(super) enum ItemDecision {
    /// Kept out of the plan, with the reason.
    Refused(PlanItemRefusal),
    /// A unit of a store its owner provider enumerates and removes. Selections
    /// are handed over per store, so one store is read once.
    Owned {
        signature_id: String,
        selection: OwnerProviderSelection,
    },
    /// A target this plan may authorize.
    Target(Box<DeleteTarget>),
}

/// A check that either passes with a value, takes the item out of the plan with
/// a stated reason, or fails the whole plan.
type Checked<T> = Result<Result<T, PlanItemRefusal>, NeatiError>;

/// The facts every item of one plan is checked against.
pub(super) struct ItemPlanner<'a> {
    pub(super) registry: &'a SignatureRegistry,
    pub(super) environment: &'a PlatformEnvironment,
    pub(super) owner_providers: &'a OwnerProviderRegistry,
    pub(super) processes: &'a dyn RunningProcessProbe,
}

impl ItemPlanner<'_> {
    pub(super) fn decide(&self, item: &ScanItem) -> Result<ItemDecision, NeatiError> {
        // Read-only adapter observations do not need a registry signature,
        // but they must always fail before any generic filesystem planning
        // is attempted. The one exception is a provider action: it owns no
        // host path either, and the signature below must still declare the
        // provider operation before it is allowed through.
        if item.risk == RiskTier::Manual && !item.lifecycle_provider_action {
            return Ok(ItemDecision::Refused(manual_refusal(item)));
        }

        if !item.has_current_disposition() {
            return Err(NeatiError::ChangedSinceScan(format!(
                "Item '{}' cleanup eligibility changed since the scan; scan again",
                item.name
            )));
        }

        if !item.allows_cleanup() {
            return Err(NeatiError::ChangedSinceScan(format!(
                "Item '{}' was not completely inspected or is inaccessible and cannot be cleaned",
                item.name
            )));
        }

        // A plan authorizes a unit, not a path string: an item that cannot
        // name the unit that produced it, or names a different path than
        // the one it deletes, is not plannable.
        if !item.unit.is_declared() {
            return Err(NeatiError::ChangedSinceScan(format!(
                "Item '{}' does not name the cleanup unit that authorized it; scan again",
                item.name
            )));
        }
        if item.unit.path != item.path {
            return Err(NeatiError::ChangedSinceScan(format!(
                "Item '{}' names a cleanup unit that does not match its path; scan again",
                item.name
            )));
        }

        // 1. Verify signature exists in registry
        let signature = self
            .registry
            .get(&item.signature_id)
            .ok_or_else(|| NeatiError::SignatureMismatch(item.signature_id.clone()))?;

        if signature.strategy == CleanStrategy::Manual {
            return Ok(ItemDecision::Refused(manual_refusal(item)));
        }

        // A manual-tier item that claims a provider unit is executable only
        // when the catalog entry declares a reviewed provider operation: a
        // discovery rule cannot carry the tier past the refusal above on
        // its own.
        let provider_owned = matches!(
            signature.strategy,
            CleanStrategy::LifecycleProvider | CleanStrategy::OwnerProvider
        );
        if item.lifecycle_provider_action != provider_owned {
            return Err(NeatiError::ChangedSinceScan(format!(
                "Item '{}' disagrees with the catalog about whether a reviewed provider owns its cleanup; scan again",
                item.name
            )));
        }
        if item.risk == RiskTier::Manual && !provider_owned {
            return Ok(ItemDecision::Refused(manual_refusal(item)));
        }

        // A provider action is dispatched by the id the catalog named, so a
        // plan that cannot name one describes a target nothing can carry
        // out. It is refused here rather than discovered at execution time.
        let provider_id = if signature.strategy == CleanStrategy::LifecycleProvider {
            match signature
                .provider_id
                .as_deref()
                .filter(|provider_id| !provider_id.trim().is_empty())
            {
                Some(provider_id) => Some(provider_id.to_string()),
                None => {
                    return Err(NeatiError::InvalidPlan(format!(
                        "Item '{}' is a lifecycle provider action whose signature names no provider; scan again",
                        item.name
                    )))
                }
            }
        } else {
            None
        };

        // The unit granularity the item claims must be the granularity the
        // signature declares, so a discovery rule cannot widen what a
        // signature authorizes.
        if item.unit.kind != signature.unit_kind() {
            return Err(NeatiError::ChangedSinceScan(format!(
                "Item '{}' claims a cleanup unit the signature does not declare; scan again",
                item.name
            )));
        }

        // The ownership the item reports must be derivable from the catalog
        // entry: either exactly what the entry states, or — when the entry
        // states nothing — the inference an enumerated child carries from its
        // own name. A message built from the plan then never describes a
        // location by a claim the catalog cannot support.
        if !ownership_is_derivable(item, signature) {
            return Err(NeatiError::ChangedSinceScan(format!(
                "Item '{}' reports ownership the catalog does not state; scan again",
                item.name
            )));
        }

        // 2. Resolve target path and strategy
        let path = PathBuf::from(&item.path);
        let strategy = signature.strategy;
        let structured_state_policy = signature.structured_state_policy();
        let process_guard = signature.process_guard_for(&path, self.environment);

        // An owner-scoped store is not a filesystem target at all. The
        // provider enumerates and removes its own units, so the checks
        // below — which exist to authorize a path — do not describe it;
        // the provider re-derives every fact it mutates on. The selection
        // is handed over once per store, so one store is read once instead of
        // once per unit.
        if strategy == CleanStrategy::OwnerProvider {
            let Some(owner_provider_id) = signature
                .provider_id
                .as_deref()
                .filter(|provider_id| !provider_id.trim().is_empty())
            else {
                return Err(NeatiError::InvalidPlan(format!(
                    "Item '{}' belongs to an owner-scoped store whose signature names no provider; scan again",
                    item.name
                )));
            };
            if self.owner_providers.get(owner_provider_id).is_none() {
                // An entry no build implements is a target nothing can
                // carry out, and it is refused for this item rather than
                // failing the rest of the selection.
                return Ok(ItemDecision::Refused(PlanItemRefusal {
                    item_id: item.id.clone(),
                    item_name: item.name.clone(),
                    reason: CleanFailureReason::ProviderUnavailable,
                    message: format!(
                        "No provider in this build implements `{owner_provider_id}`, so this store cannot be cleaned here"
                    ),
                }));
            }
            return Ok(ItemDecision::Owned {
                signature_id: signature.id.clone(),
                selection: OwnerProviderSelection {
                    item_id: item.id.clone(),
                    name: item.name.clone(),
                    path: path.clone(),
                    expected_bytes: item.cleanable_bytes(),
                },
            });
        }

        // A provider action is not a filesystem operation at all: it owns
        // no host path, so the pseudo location carries no deletion
        // authority, and the checks below — which exist to authorize a
        // path — do not apply to it. The provider re-derives its own state
        // at execution time instead.
        //
        // `DockerPrune` uses pseudo paths (e.g. docker://images/dangling) and
        // dedicated Docker CLI adapters; a lifecycle provider uses the stable
        // location its own implementation declares.
        let identity = if matches!(
            strategy,
            CleanStrategy::DockerPrune | CleanStrategy::LifecycleProvider
        ) {
            None
        } else {
            match self.authorize_path(item, signature, &path, &process_guard)? {
                Ok(identity) => identity,
                Err(refusal) => return Ok(ItemDecision::Refused(refusal)),
            }
        };

        Ok(ItemDecision::Target(Box::new(DeleteTarget {
            deletion_disposition: signature.deletion_disposition,
            item_id: item.id.clone(),
            signature_id: item.signature_id.clone(),
            name: item.name.clone(),
            path,
            strategy,
            expected_bytes: item.cleanable_bytes(),
            risk: item.risk,
            identity,
            exclusions: signature.exclusions.clone(),
            min_age_days: signature.min_age_days,
            unit: item.unit.clone(),
            target_kind: item.entry_kind,
            owner: item.ownership.clone(),
            process_guard,
            structured_state_policy,
            provider_id,
            requires_confirmation: item.requires_confirmation,
        })))
    }

    /// Authorizes a filesystem location: DeleteContents, DeleteDirectory and
    /// ExternalCommand. Returns the identity execution compares against, or why
    /// this item leaves the plan.
    fn authorize_path(
        &self,
        item: &ScanItem,
        signature: &Signature,
        path: &Path,
        process_guard: &RunningProcessPolicy,
    ) -> Checked<Option<CleanupIdentity>> {
        let anchors = if signature.paths.is_empty() {
            None
        } else {
            // The roots that authorize this path, re-derived from the
            // signature: a literal root, a selected root, or a parent
            // of one for a signature that enumerates children.
            let resolved_roots = self
                .registry
                .authorizing_roots(signature, path, self.environment);
            if resolved_roots.is_empty() {
                return Err(NeatiError::SignatureMismatch(item.signature_id.clone()));
            }
            Some(resolved_roots)
        };
        // 2b-4. The location itself. One that is gone since the scan
        //       is already what the person asked for, so it leaves the
        //       plan and the rest of the selection goes on (#574).
        //       Every other failure still refuses the whole plan.
        match validate_location(path, anchors.as_deref(), self.environment) {
            Ok(()) => {}
            Err(error) if crate::safety::is_already_absent(&error) => {
                return Ok(Err(safety_refusal(
                    item,
                    CleanFailureReason::NotFound,
                    "Already gone; there is nothing left to remove.",
                )));
            }
            Err(error) => return Err(error),
        }

        // 2c. A keep-newest signature (#480) never plans the unit its
        //     siblings show to be newest now, whatever the scan saw.
        if crate::models::retains_newest_version(&signature.id) {
            if let Some(reason) = crate::scanner::retention::retention_of(path) {
                return Ok(Err(safety_refusal(
                    item,
                    CleanFailureReason::ChangedSinceScan,
                    reason.explanation(),
                )));
            }
        }

        // 5. Capture current file identity for TOCTOU protection
        let identity = (path.exists() || SymlinkGuard::is_symlink(path))
            .then(|| ToctouGuard::capture(path))
            .flatten();

        if let Some(refusal) = Self::structured_state_refusal(item, signature, path) {
            return Ok(Err(refusal));
        }
        if let Some(refusal) = self.running_owner_refusal(item, process_guard) {
            return Ok(Err(refusal));
        }

        // 7. The entry kind the scan observed must still hold, so a
        //    plan states the kind of object it intends to delete.
        if let Some(current_kind) = entry_kind_at(path) {
            if current_kind != item.entry_kind {
                return Err(NeatiError::ChangedSinceScan(format!(
                    "`{}` changed kind since the scan; scan again before cleaning",
                    item.name
                )));
            }
        }
        Ok(Ok(identity))
    }

    fn structured_state_refusal(
        item: &ScanItem,
        signature: &Signature,
        path: &Path,
    ) -> Option<PlanItemRefusal> {
        let policy = signature.structured_state_policy();
        // 6. Structured state is not generic cleanup's to remove. The
        //    execution guard refuses it too; refusing here keeps a plan
        //    from offering a target that could never be cleaned.
        if let Some((kind, _)) = crate::safety::validator::structured_state_at(path) {
            if !policy.permits(kind) {
                return Some(safety_refusal(
                    item,
                    CleanFailureReason::StructuredStore,
                    format!(
                        "This unit is a {}; only a dedicated owner cleaner may remove it.",
                        kind.display_name()
                    ),
                ));
            }
        }
        if matches!(
            signature.strategy,
            CleanStrategy::DeleteContents | CleanStrategy::DeleteDirectory
        ) && path.is_dir()
        {
            match crate::safety::validator::structured_descendant_with_policy(path, policy) {
                Ok(Some((_nested, kind))) => {
                    return Some(safety_refusal(
                        item,
                        CleanFailureReason::StructuredStore,
                        format!(
                            "This unit contains a {}; only a dedicated owner cleaner may remove the unit.",
                            kind.display_name()
                        ),
                    ));
                }
                Err(error) => {
                    return Some(safety_refusal(
                        item,
                        CleanFailureReason::SafetyBoundary,
                        format!(
                            "The unit could not be completely inspected before cleanup: {error}"
                        ),
                    ));
                }
                Ok(None) => {}
            }
        }
        None
    }

    fn running_owner_refusal(
        &self,
        item: &ScanItem,
        process_guard: &RunningProcessPolicy,
    ) -> Option<PlanItemRefusal> {
        if !process_guard.is_empty() {
            match self.processes.running(process_guard) {
                Some(running) if running.is_empty() => {}
                Some(running) => {
                    return Some(safety_refusal(
                        item,
                        CleanFailureReason::SafetyBoundary,
                        format!(
                            "Close the cache owner before cleanup: {}",
                            running.join(", ")
                        ),
                    ));
                }
                None => {
                    return Some(safety_refusal(
                        item,
                        CleanFailureReason::SafetyBoundary,
                        "The cache owner process state could not be verified",
                    ));
                }
            }
        }
        None
    }
}
