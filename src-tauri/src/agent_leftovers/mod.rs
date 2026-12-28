//! Processes a coding agent started and left running after its session ended.
//!
//! An agent starts dev servers, watchers and MCP servers, and some of them
//! outlive the session. macOS then hands them to launchd, where nothing shows
//! who started them. This context finds them and, once a person has confirmed,
//! asks them to exit.
//!
//! - [`rule`] decides, from a stated process table, what is a leftover and
//!   what may be stopped. It reads nothing itself.
//! - [`processes`] reads the native process table.
//! - [`stop`] stops exactly what was shown, after checking it again.
//!
//! Only Claude Code is covered, because it documents the marks it leaves in
//! the environment of what it starts. Having launchd as a parent is never
//! evidence on its own: most apps and services do.

pub mod processes;
pub mod rule;
pub mod stop;

pub use processes::NativeProcessTable;
pub use rule::{Hold, LeftoverUnit, ObservedProcess, StartedAs};
pub use stop::{stop_unit, ProcessTable, StopOutcome};
