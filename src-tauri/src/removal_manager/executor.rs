//! The only production path from a reviewed plan to the removal backend.

use super::*;

/// Permanently removes reviewed targets, one at a time.
///
/// The executor owns the backend, so the raw port is not reachable from a
/// command, a service, or any other module that could hand it a path: the only
/// production call site is [`Self::execute`], which validates each target
/// immediately before removal.
pub struct RemovalExecutor {
    backend: Arc<dyn neati_platform::RemovalBackend>,
    /// Replaces the native final use probe in tests only (#489).
    final_use_probe: Option<Arc<neati_platform::temporary_storage::FinalUseProbe>>,
    /// The open-file check repeated immediately before a project build output
    /// is removed (#494). Native in production.
    open_files: Arc<dyn neati_platform::open_files::OpenFileProbe>,
}

impl RemovalExecutor {
    /// Builds the executor with the backend this process removes through.
    ///
    /// The composition root decides which adapter is in use — the native one in
    /// production, a recording one in a test — and every reviewed-storage
    /// workflow goes through that decision.
    pub fn new(backend: Arc<dyn neati_platform::RemovalBackend>) -> Self {
        Self {
            backend,
            final_use_probe: None,
            open_files: Arc::new(neati_platform::open_files::NativeOpenFileProbe),
        }
    }

    /// Supplies the open-file check used before a build output is removed,
    /// so a test states the use it wants instead of depending on lsof timing.
    pub fn with_open_file_probe(
        mut self,
        probe: Arc<dyn neati_platform::open_files::OpenFileProbe>,
    ) -> Self {
        self.open_files = probe;
        self
    }

    /// Supplies the final use probe, so a test's verdict does not depend on
    /// how fast `lsof` answers on a loaded runner (#489). Production always
    /// uses the native probe; this does not exist outside tests.
    #[cfg(test)]
    pub(crate) fn with_final_use_probe(
        mut self,
        probe: Arc<neati_platform::temporary_storage::FinalUseProbe>,
    ) -> Self {
        self.final_use_probe = Some(probe);
        self
    }

    /// Removes every target of `plan`, validating each immediately before removal.
    pub fn execute(
        &self,
        environment: &PlatformEnvironment,
        mut plan: RemovalPlan,
    ) -> RemovalResult {
        // Trims remove units inside a kept build folder (#537); everything
        // else is a whole reviewed target.
        let (trims, whole): (Vec<RemovalTarget>, Vec<RemovalTarget>) =
            plan.targets.drain(..).partition(|target| {
                matches!(
                    &target.scope,
                    RemovalScope::DeveloperArtifact { stale_units, .. } if !stale_units.is_empty()
                )
            });
        plan.targets = whole;
        let mut result = self.execute_whole(environment, plan);
        for target in &trims {
            self.execute_trim(environment, target, &mut result);
        }
        result
    }

    /// Removes the frozen superseded units of one build folder (#537). The
    /// folder's scope, ownership and an exact open-file check of the whole
    /// folder are re-derived first; each unit is then re-checked immediately
    /// before the identity-bound backend removes it, and a unit a build used
    /// since review stays.
    fn execute_trim(
        &self,
        environment: &PlatformEnvironment,
        target: &RemovalTarget,
        result: &mut RemovalResult,
    ) {
        let RemovalScope::DeveloperArtifact { stale_units, .. } = &target.scope else {
            return;
        };
        let refused = validate_target_with_probe(environment, target, &probe_ownership)
            .err()
            .or_else(|| build_output_use_refusal(target, self.open_files.as_ref()).err());
        if let Some(message) = refused {
            result.skipped_count += 1;
            result.items.push(RemovalItemResult {
                item_id: target.item_id.clone(),
                success: false,
                message,
            });
            return;
        }
        let mut removed = 0usize;
        let mut removed_bytes = 0u64;
        let mut kept: std::collections::BTreeMap<String, usize> = Default::default();
        for unit in stale_units {
            let check =
                || match crate::developer_artifacts::cargo_units::refusal_now(&target.path, unit) {
                    Some(reason) => Err(reason.to_string()),
                    None => Ok(()),
                };
            let outcome = check().and_then(|()| {
                self.backend.remove_checked(
                    &target.path.join(&unit.relative),
                    unit.identity.entity(),
                    &|_| check(),
                )
            });
            match outcome {
                Ok(()) => {
                    removed += 1;
                    removed_bytes = removed_bytes.saturating_add(unit.allocated_bytes);
                }
                Err(reason) => *kept.entry(reason).or_default() += 1,
            }
        }
        let kept_count: usize = kept.values().sum();
        let reasons = kept
            .iter()
            .map(|(reason, count)| format!("{count} kept: {reason}"))
            .collect::<Vec<_>>()
            .join(" ");
        if removed == 0 {
            result.failed_count += 1;
            result.items.push(RemovalItemResult {
                item_id: target.item_id.clone(),
                success: false,
                message: format!("No superseded build unit was removed. {reasons}"),
            });
            return;
        }
        if target.size_is_lower_bound || kept_count > 0 {
            result.size_is_lower_bound |= target.size_is_lower_bound;
        }
        result.removed_count += 1;
        result.removed_allocated_size = result.removed_allocated_size.saturating_add(removed_bytes);
        result.items.push(RemovalItemResult {
            item_id: target.item_id.clone(),
            success: true,
            message: if kept_count == 0 {
                format!("Permanently removed {removed} superseded build units")
            } else {
                format!("Permanently removed {removed} superseded build units. {reasons}")
            },
        });
    }

    fn execute_whole(&self, environment: &PlatformEnvironment, plan: RemovalPlan) -> RemovalResult {
        let backend = self.backend.as_ref();
        let final_use_probe: &dyn Fn(
            &PlatformEnvironment,
            &std::path::Path,
            &[i32],
        ) -> neati_core::application::dto::temporary_storage::TemporaryUsageObservation =
            match &self.final_use_probe {
                Some(probe) => probe.as_ref(),
                None => &neati_platform::temporary_storage::native_final_use_probe,
            };
        Self::execute_with(environment, plan, |approved| {
            if let RemovalScope::DeveloperArtifact {
                project_root,
                kind,
                framework_fingerprint: Some(expected),
                framework_snapshot: Some(snapshot),
                ..
            } = &approved.target().scope
            {
                return neati_platform::temporary_storage::remove_reviewed_framework_unit_with_probe(
                    environment,
                    snapshot,
                    backend,
                    final_use_probe,
                    &|staged| {
                        let ownership =
                            neati_platform::artifact_ownership::probe_staged_artifact_ownership(
                                environment,
                                project_root,
                                approved.path(),
                                staged,
                                &AtomicBool::new(false),
                            );
                        if let Some(reason) = ownership.refusal_message() {
                            return Err(reason.into());
                        }
                        crate::developer_artifacts::recheck_staged_framework_contract(
                            environment,
                            project_root,
                            staged,
                            *kind,
                            expected,
                        )
                    },
                    &|| {
                        crate::developer_artifacts::recheck_framework_metadata(
                            project_root,
                            *kind,
                            expected,
                        )
                    },
                );
            }
            let open_files = self.open_files.as_ref();
            backend.remove_checked(
                approved.path(),
                approved.target().identity.entity(),
                &|_| {
                    validate_target_with_probe(environment, approved.target(), &probe_ownership)?;
                    build_output_use_refusal(approved.target(), open_files)
                },
            )
        })
    }

    pub(super) fn execute_with<F>(
        environment: &PlatformEnvironment,
        plan: RemovalPlan,
        remove_permanently: F,
    ) -> RemovalResult
    where
        F: FnMut(&ApprovedRemovalTarget<'_>) -> Result<(), String>,
    {
        Self::execute_with_probe(environment, plan, remove_permanently, &probe_ownership)
    }

    pub(super) fn execute_with_probe<F>(
        environment: &PlatformEnvironment,
        plan: RemovalPlan,
        mut remove_permanently: F,
        ownership_probe: &OwnershipProbe<'_>,
    ) -> RemovalResult
    where
        F: FnMut(&ApprovedRemovalTarget<'_>) -> Result<(), String>,
    {
        let mut result = RemovalResult {
            removed_count: 0,
            failed_count: 0,
            skipped_count: 0,
            removed_allocated_size: 0,
            items: Vec::new(),
            size_is_lower_bound: false,
        };

        let app_uninstall = matches!(
            plan.targets.first().map(|target| &target.scope),
            Some(RemovalScope::AppBundle)
        );
        let mut app_bundle_removed = !app_uninstall;

        for (index, target) in plan.targets.into_iter().enumerate() {
            if app_uninstall && index > 0 && !app_bundle_removed {
                result.skipped_count += 1;
                result.items.push(RemovalItemResult {
                    item_id: target.item_id,
                    success: false,
                    message: "Skipped because the reviewed app bundle was not permanently removed."
                        .to_string(),
                });
                continue;
            }
            match validate_target_with_probe(environment, &target, ownership_probe) {
                Ok(approved) => match remove_permanently(&approved) {
                    Ok(()) => {
                        if matches!(target.scope, RemovalScope::AppBundle) {
                            app_bundle_removed = true;
                        }
                        if target.size_is_lower_bound {
                            result.size_is_lower_bound = true;
                        }
                        result.removed_count += 1;
                        result.removed_allocated_size = result
                            .removed_allocated_size
                            .saturating_add(target.allocated_size);
                        result.items.push(RemovalItemResult {
                            item_id: target.item_id,
                            success: true,
                            message: "Permanently removed".to_string(),
                        });
                    }
                    Err(message) => {
                        result.failed_count += 1;
                        result.items.push(RemovalItemResult {
                            item_id: target.item_id,
                            success: false,
                            // A refused removal reads as a generic OS error; when
                            // the policy explains it, the text says so.
                            message: neati_platform::environment::describe_access_refusal(
                                environment,
                                Path::new(&target.path),
                                &message,
                            ),
                        });
                    }
                },
                Err(error) => {
                    result.skipped_count += 1;
                    result.items.push(RemovalItemResult {
                        item_id: target.item_id,
                        success: false,
                        message: error,
                    });
                }
            }
        }
        result
    }
}
