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
use std::process::Output;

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
    let left = match fs::symlink_metadata(&record.path) {
        // Gone, even if Git then failed with its own record of it.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(record.item.allocated_bytes)
        }
        Err(_) => "neati cannot see whether the folder is gone",
        Ok(_) => "the folder is still there",
    };
    answer?;
    Err(RemovalError::Stopped(format!(
        "Git reported success, but {left}."
    )))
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

/// Lets Git remove the checkout.
fn run_git_removal(
    environment: &PlatformEnvironment,
    record: &WorktreeRecord,
) -> Result<(), RemovalError> {
    let command = git(
        environment,
        &record.repository,
        &[os("worktree"), os("remove"), record.path.as_os_str()],
    )
    .map_err(refused)?;
    let output = subprocess::run_with_timeout(command, REMOVE_TIMEOUT);
    let ending = Ending::of(&output);
    let Err(reason) = answer(output) else {
        return Ok(());
    };
    let still_listed = list_worktrees(environment, &record.repository)
        .map(|listed| listed.iter().skip(1).any(|it| it.path == record.path))
        .ok();
    Err(left_behind(ending, reason, still_listed, &record.item.path))
}

fn refused(reason: String) -> RemovalError {
    RemovalError::Failed(format!("Git did not remove it: {reason}"))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ending {
    /// Git refused before it deleted anything, or never began.
    Refused,
    /// There was something it could not delete.
    Midway,
    Killed,
    /// It ran out of time, or nobody saw how it ended.
    Unseen,
}

impl Ending {
    fn of(output: &Result<Output, SubprocessError>) -> Self {
        match output {
            Ok(output) => match output.status.code() {
                // `fatal:` and `usage:`. A file it cannot delete makes it 255.
                Some(128 | 129) => Self::Refused,
                Some(_) => Self::Midway,
                None => Self::Killed,
            },
            Err(SubprocessError::SpawnFailed(..)) => Self::Refused,
            Err(_) => Self::Unseen,
        }
    }
}

/// How a removal that went wrong ended. Once Git started, it deletes up to the
/// first file it cannot delete and then forgets the worktree all the same, if
/// it can. So only one that Git refused was left as it was. `still_listed` is
/// `None` when nobody can tell.
fn left_behind(
    ending: Ending,
    reason: String,
    still_listed: Option<bool>,
    path: &str,
) -> RemovalError {
    if ending == Ending::Refused {
        return refused(reason);
    }
    let forgotten = match still_listed {
        Some(false) => " and no longer knows this worktree",
        Some(true) | None => "",
    };
    let reason = match ending {
        Ending::Killed => "something else ended it".to_string(),
        Ending::Refused | Ending::Midway | Ending::Unseen => reason,
    };
    RemovalError::Stopped(format!(
        "Git stopped midway{forgotten}: {reason}. What is left is in {path}. The branch and its commits are still in the repository."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_git_refused_was_left_as_it_was() {
        for (ending, still_listed, untouched, forgotten) in [
            (Ending::Refused, Some(true), true, false),
            // Somebody else removed it a moment ago.
            (Ending::Refused, Some(false), true, false),
            (Ending::Midway, Some(false), false, true),
            // It could not delete its own record either.
            (Ending::Midway, Some(true), false, false),
            (Ending::Midway, None, false, false),
            (Ending::Killed, Some(true), false, false),
            (Ending::Unseen, Some(true), false, false),
        ] {
            let case = format!("{ending:?}, {still_listed:?}");
            let error = left_behind(ending, "fatal".into(), still_listed, "~/app-wt");
            assert_eq!(
                matches!(error, RemovalError::Failed(_)),
                untouched,
                "{case}"
            );
            assert_eq!(
                error.to_string().contains("no longer knows"),
                forgotten,
                "{case}"
            );
            assert_eq!(error.to_string().contains("~/app-wt"), !untouched, "{case}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn how_git_ended_tells_a_refusal_from_a_removal_that_broke_off() {
        let ending = |script: &str| {
            let mut command = std::process::Command::new("/bin/sh");
            command.args(["-c", script]);
            Ending::of(&subprocess::run_with_timeout(
                command,
                Duration::from_secs(20),
            ))
        };
        assert_eq!(ending("exit 128"), Ending::Refused);
        assert_eq!(ending("exit 255"), Ending::Midway);
        assert_eq!(ending("kill -9 $$"), Ending::Killed);
    }
}
