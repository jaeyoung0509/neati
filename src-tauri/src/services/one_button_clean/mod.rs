//! One-button Clean as an interface-agnostic use case (#498).
//!
//! The app's Clean button and `neati clean` remove the same set: the caches
//! the backend marks `AutoCleanable`, the project artifacts it preselects in
//! the saved project folders, and the finished worktrees the person's rule
//! includes (#505). This use case owns the orchestration — scan both
//! inventories, choose the backend's set, narrow it by reference, remove the
//! chosen units, merge the reports — behind ports, so a terminal, a window or
//! a test drives it the same way and none of them re-implements a rule.

pub mod adapters;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod ports;
pub mod selection;
pub mod sessions;
#[cfg(test)]
mod tests;
pub mod words;

use std::sync::Arc;

use crate::models::{CleanStatus, CleanupEligibility};
use crate::services::ports::{ActivityPort, PortFuture};

use ports::{
    CacheCleanup, CleanOutcome, CleanPreview, CleanRequest, CleanUseCase, OneButtonError,
    ProjectCleanup, RemovalReport, ReviewSummary, UnitOutcome, WorktreeCleanup,
};
use selection::{
    cache_candidates, narrow, project_candidates, worktree_candidates, Candidate, Selected, Source,
};

pub struct OneButtonClean {
    caches: Arc<dyn CacheCleanup>,
    projects: Arc<dyn ProjectCleanup>,
    worktrees: Arc<dyn WorktreeCleanup>,
}

impl OneButtonClean {
    pub fn new(
        caches: Arc<dyn CacheCleanup>,
        projects: Arc<dyn ProjectCleanup>,
        worktrees: Arc<dyn WorktreeCleanup>,
    ) -> Self {
        Self {
            caches,
            projects,
            worktrees,
        }
    }

    async fn preview_inner(
        &self,
        request: CleanRequest,
        activity: Arc<dyn ActivityPort>,
    ) -> Result<CleanPreview, OneButtonError> {
        let mut candidates = Vec::new();
        let mut review = ReviewSummary::default();

        let caches = if request.caches {
            let scan = match request
                .reuse_current
                .then(|| self.caches.current())
                .flatten()
            {
                Some(scan) => scan,
                None => {
                    activity.entered(Source::Cache);
                    self.caches.scan(activity.clone()).await?
                }
            };
            let chosen = self.caches.one_button_ids(&scan)?;
            candidates.extend(cache_candidates(&scan, &chosen));
            review.items += scan.eligibility.items(CleanupEligibility::Reviewable);
            review.bytes += scan
                .eligibility
                .cleanable_bytes(CleanupEligibility::Reviewable);
            Some(scan)
        } else {
            None
        };

        let projects = if request.projects {
            let inventory = match request
                .reuse_current
                .then(|| self.projects.current())
                .flatten()
            {
                Some(inventory) => inventory,
                None => {
                    activity.entered(Source::Project);
                    self.projects.scan(activity.clone()).await?
                }
            };
            if let Some(result) = &inventory.result {
                for item in result.items.iter().filter(|item| !item.selected_by_default) {
                    review.items += 1;
                    review.bytes += item.allocated_bytes;
                }
                candidates.extend(project_candidates(result));
            }
            Some(inventory)
        } else {
            None
        };

        let worktrees =
            if request.worktrees && (request.worktree_inventory || self.worktrees.rule_enabled()) {
                let inventory = match request
                    .reuse_current
                    .then(|| self.worktrees.current())
                    .flatten()
                {
                    Some(inventory) => inventory,
                    None => {
                        activity.entered(Source::Worktree);
                        self.worktrees.scan(activity).await?
                    }
                };
                // Finished worktrees the rule leaves out are waiting for review.
                for item in inventory
                    .items
                    .iter()
                    .filter(|item| item.is_removable() && !item.selected_by_default)
                {
                    review.items += 1;
                    review.bytes += item.allocated_bytes;
                }
                candidates.extend(worktree_candidates(&inventory));
                Some(inventory)
            } else {
                None
            };

        let Selected { chosen, covered } = narrow(candidates, &request.only, &request.skip)?;
        Ok(CleanPreview {
            total_bytes: chosen.iter().map(|candidate| candidate.bytes).sum(),
            chosen,
            covered,
            review,
            caches,
            projects,
            worktrees,
        })
    }

    async fn execute_inner(
        &self,
        preview: &CleanPreview,
        activity: Arc<dyn ActivityPort>,
    ) -> Result<CleanOutcome, OneButtonError> {
        let chosen = &preview.chosen;
        let mut outcome = CleanOutcome::default();
        // Parts that were refused as a whole, and whether another one answered.
        let mut refusal = None;
        let mut answered = false;

        let cache_ids = backend_ids(chosen, Source::Cache);
        if let (Some(scan), false) = (&preview.caches, cache_ids.is_empty()) {
            activity.entered(Source::Cache);
            let report = self
                .caches
                .remove(scan.scan_id.clone(), cache_ids, activity.clone())
                .await;
            answered |= report.as_ref().is_ok_and(|part| !part.units.is_empty());
            refusal = record(&mut outcome, report, chosen, Source::Cache).or(refusal);
        }

        let project_ids = backend_ids(chosen, Source::Project);
        let project_scan = preview
            .projects
            .as_ref()
            .and_then(|inventory| inventory.result.as_ref());
        if let (Some(result), false) = (project_scan, project_ids.is_empty()) {
            activity.entered(Source::Project);
            let report = self
                .projects
                .remove(result.scan_id.clone(), project_ids, activity.clone())
                .await;
            answered |= report.as_ref().is_ok_and(|part| !part.units.is_empty());
            refusal = record(&mut outcome, report, chosen, Source::Project).or(refusal);
        }

        let worktree_ids = backend_ids(chosen, Source::Worktree);
        if let (Some(inventory), false) = (&preview.worktrees, worktree_ids.is_empty()) {
            activity.entered(Source::Worktree);
            let report = self
                .worktrees
                .remove(inventory.scan_id.clone(), worktree_ids, activity)
                .await;
            answered |= report.as_ref().is_ok_and(|part| !part.units.is_empty());
            refusal = record(&mut outcome, report, chosen, Source::Worktree).or(refusal);
        }
        match refusal {
            // Nothing happened at all: one reason says more than the same
            // reason repeated for every unit.
            Some(message) if !answered => Err(OneButtonError::Unavailable(message)),
            _ => Ok(outcome),
        }
    }
}

impl CleanUseCase for OneButtonClean {
    fn preview(
        &self,
        request: CleanRequest,
        activity: Arc<dyn ActivityPort>,
    ) -> PortFuture<'_, Result<CleanPreview, OneButtonError>> {
        Box::pin(self.preview_inner(request, activity))
    }

    fn execute<'a>(
        &'a self,
        preview: &'a CleanPreview,
        activity: Arc<dyn ActivityPort>,
    ) -> PortFuture<'a, Result<CleanOutcome, OneButtonError>> {
        Box::pin(self.execute_inner(preview, activity))
    }
}

fn backend_ids(chosen: &[Candidate], source: Source) -> Vec<String> {
    chosen
        .iter()
        .filter(|candidate| candidate.source == source)
        .map(|candidate| candidate.backend_id.clone())
        .collect()
}

/// Folds one part of a run into the outcome. A part that was refused as a
/// whole becomes a failure per unit, so the result still says what the other
/// parts removed (#600). Returns that refusal.
fn record(
    outcome: &mut CleanOutcome,
    report: Result<RemovalReport, String>,
    chosen: &[Candidate],
    source: Source,
) -> Option<String> {
    let part = || chosen.iter().filter(|candidate| candidate.source == source);
    match report {
        Ok(report) => {
            outcome.reclaimed_bytes += report.reclaimed_bytes;
            for unit in report.units {
                let chosen = part().find(|candidate| candidate.backend_id == unit.backend_id);
                outcome.units.push(match chosen {
                    Some(candidate) => UnitOutcome::of(candidate, unit.status, unit.message),
                    None => UnitOutcome {
                        reference: unit.backend_id.clone(),
                        name: unit.backend_id,
                        status: unit.status,
                        message: unit.message,
                    },
                });
            }
            None
        }
        Err(message) => {
            outcome.units.extend(
                part().map(|unit| UnitOutcome::of(unit, CleanStatus::Failed, message.clone())),
            );
            Some(message)
        }
    }
}
