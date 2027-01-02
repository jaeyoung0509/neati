//! Removing a finished worktree: the typed owner adapter (#505).
//!
//! Every fact the scan used is re-derived immediately before removal: the
//! folder is the same entity, Git still lists it as a linked worktree of the
//! same repository, it is not locked, `git status` is still empty, its commit
//! is still reachable, it is still inactive, it holds no ignored file the
//! person was not told about, and an exact open-file check proves it idle.
//! Only then does Git remove it, with fixed arguments and never `--force`, so
//! Git refuses a checkout that became dirty in between. The branch and its
//! commits stay in the repository.

use super::*;
use neati_platform::RemovalError;

/// Git removes the whole checkout, including ignored build output, which can
/// take a while for a large tree. A run that times out is reported, never
/// retried, because partial removal cannot be rolled back.
const REMOVE_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// Why a worktree was not removed, in words a person can act on.
fn refusal(state: WorktreeState, reason: Option<String>) -> String {
    match state {
        WorktreeState::Finished => "It is no longer finished.".into(),
        WorktreeState::RecentlyActive => {
            "Skipped because it was worked on recently or a process works inside it.".into()
        }
        WorktreeState::ActivityUnknown => {
            "Skipped because when it was last worked on could not be observed.".into()
        }
        WorktreeState::HasChanges => {
            "Skipped because it now has uncommitted or untracked changes.".into()
        }
        WorktreeState::HasSubmodules => "Skipped because it has submodules.".into(),
        WorktreeState::Locked => "Skipped because it is locked in Git.".into(),
        WorktreeState::CommitsOnlyHere => {
            "Skipped because its commit is not on any branch or tag.".into()
        }
        WorktreeState::InUse => "Skipped because a running process has files open in it.".into(),
        WorktreeState::UseUnknown => {
            "Skipped because neati could not confirm that nothing is using it. Close tools that may use it and try again.".into()
        }
        WorktreeState::Missing => "Skipped because the folder is gone.".into(),
        WorktreeState::Refused => reason.unwrap_or_else(|| "Skipped because it could not be checked.".into()),
    }
}

/// Why the worktree could not be removed now, looking at everything except
/// the processes inside it. `None` when only they could be in the way (#591).
pub fn blocked_without_processes(
    environment: &PlatformEnvironment,
    record: &WorktreeRecord,
    observation: &Observation<'_>,
) -> Option<String> {
    let entry = match listed_entry(environment, record) {
        Ok(entry) => entry,
        Err(reason) => return Some(reason),
    };
    pre_use_verdict(
        environment,
        &record.repository,
        &entry,
        &Observation {
            working_directories: &Vec::new,
            ..*observation
        },
        &mut None,
        &mut Observed::default(),
    )
    .err()
    .map(|(state, reason)| refusal(state, reason))
}

/// Git's current entry for `record`, whose folder must still be the same one.
fn listed_entry(
    environment: &PlatformEnvironment,
    record: &WorktreeRecord,
) -> Result<ListedWorktree, String> {
    let identity = crate::large_files::identity_from_path(&record.path)
        .ok_or_else(|| "Skipped because the folder moved or became a link.".to_string())?;
    if !record
        .identity
        .as_ref()
        .is_some_and(|expected| expected.same_entity(&identity))
    {
        return Err("Skipped because the folder was replaced after the review.".into());
    }
    list_worktrees(environment, &record.repository)?
        .into_iter()
        .skip(1)
        .find(|entry| !entry.bare && entry.path == record.path)
        .ok_or_else(|| {
            "Skipped because Git no longer lists it as a worktree of this repository.".to_string()
        })
}

/// Re-derives every fact and removes the worktree through Git. Returns the
/// bytes the scan measured, which is not a free-space delta.
pub fn remove(
    environment: &PlatformEnvironment,
    record: &WorktreeRecord,
    observation: &Observation<'_>,
) -> Result<u64, RemovalError> {
    still_removable(environment, record, observation).map_err(RemovalError::Kept)?;
    let answer = run_git_removal(environment, record);
    if fs::symlink_metadata(&record.path).is_err() {
        // Gone, even if Git then failed with its own record of it.
        return Ok(record.item.allocated_bytes);
    }
    answer?;
    Err(RemovalError::Stopped(
        "Git reported success, but the folder is still there.".into(),
    ))
}

/// Everything that decided the worktree is finished, asked again.
fn still_removable(
    environment: &PlatformEnvironment,
    record: &WorktreeRecord,
    observation: &Observation<'_>,
) -> Result<(), String> {
    let entry = listed_entry(environment, record)?;
    let mut working = None;
    let mut observed = Observed::default();
    pre_use_verdict(
        environment,
        &record.repository,
        &entry,
        observation,
        &mut working,
        &mut observed,
    )
    .map_err(|(state, reason)| refusal(state, reason))?;
    if !ignored::was_agreed_to(&observed.only_here, &record.only_here) {
        return Err(
            "Skipped because files that Git ignores and that exist only there are new or changed. Scan again to see them."
                .into(),
        );
    }
    let use_state = (observation.use_probe)(std::slice::from_ref(&record.path), &|| false);
    match use_state.first() {
        Some(OpenFileState::Idle) => Ok(()),
        Some(OpenFileState::InUse) => Err(refusal(WorktreeState::InUse, None)),
        _ => Err(refusal(WorktreeState::UseUnknown, None)),
    }
}

/// Lets Git remove the checkout. Once Git started, it deletes up to the first
/// file it cannot delete and then forgets the worktree all the same. So only a
/// worktree that is still listed was left as it was.
fn run_git_removal(
    environment: &PlatformEnvironment,
    record: &WorktreeRecord,
) -> Result<(), RemovalError> {
    let refused = |reason: String| RemovalError::Failed(format!("Git did not remove it: {reason}"));
    let command = git(
        environment,
        &record.repository,
        &[os("worktree"), os("remove"), record.path.as_os_str()],
    )
    .map_err(refused)?;
    let output = subprocess::run_with_timeout(command, REMOVE_TIMEOUT);
    let ran_out_of_time = matches!(output, Err(SubprocessError::Timeout(..)));
    let Err(reason) = answer(output) else {
        return Ok(());
    };
    let still_listed = listed_entry(environment, record).is_ok();
    if still_listed && !ran_out_of_time {
        return Err(refused(reason));
    }
    let forgotten = if still_listed {
        ""
    } else {
        " and no longer knows this worktree"
    };
    Err(RemovalError::Stopped(format!(
        "Git stopped midway{forgotten}: {reason}. What is left is in {}. The branch and its commits are still in the repository.",
        record.item.path
    )))
}
