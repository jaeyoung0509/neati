//! Whether a running process makes a planned cleanup unsafe.
//!
//! The catalog states which executables guard a signature (a compiler or
//! runtime that holds its own cache open); this module answers the other half
//! of the question by looking at the process table. Both halves are needed
//! together, which is why the check is evaluated at execution time against the
//! policy the plan carried, rather than by looking a signature up again: the
//! plan is what was authorized, and the guard must judge what was authorized.
//!
//! A refusal here is per target. It never falls back to a broader deletion and
//! never retries: a cache whose owner is running stays where it is until the
//! user closes the tool, which is the outcome the user asked for.

use neati_core::domain::cleanup::{RunningProcessPolicy, RunningProcessProbe};

/// The process-table port an owner-scoped provider reads through.
///
/// The provider must decide whether a store's owner is idle, and the process
/// table belongs to this module — the one that already reads it for the
/// execution guard. `None` is the honest answer when the table cannot be read:
/// an owner provider must fail closed rather than read an unreadable table as
/// an idle owner.
pub struct SysinfoProcessProbe;

impl RunningProcessProbe for SysinfoProcessProbe {
    fn running(&self, guard: &RunningProcessPolicy) -> Option<Vec<String>> {
        if guard.is_empty() {
            return Some(Vec::new());
        }
        crate::applications::RunningApplications::probe().running_executables(guard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_policy_never_blocks() {
        assert_eq!(
            SysinfoProcessProbe.running(&RunningProcessPolicy::none()),
            Some(Vec::new())
        );
    }

    /// The probe reads the live process table: a guard naming something that
    /// cannot be running reports nothing rather than failing.
    #[test]
    fn the_live_probe_answers_without_a_false_positive() {
        let policy =
            RunningProcessPolicy::guarding(vec!["neati-guard-fixture-never-running".into()]);
        assert_eq!(SysinfoProcessProbe.running(&policy), Some(Vec::new()));
    }
}
