//! The process table an integration test states instead of reading (#563).
//!
//! A test that plans or executes against the machine's own process table fails
//! while Xcode or a compiler happens to be open, which hides real failures.
use neati_lib::applications::RunningApplications;

/// A readable process table in which exactly `names` run.
pub fn running(names: &[&str]) -> RunningApplications {
    RunningApplications::from_process_names(names.iter().map(|name| name.to_string()))
}

/// A readable process table in which nothing that owns a cache runs. An empty
/// table would mean "unknown", which blocks every guarded unit.
pub fn idle() -> RunningApplications {
    running(&["launchd"])
}
