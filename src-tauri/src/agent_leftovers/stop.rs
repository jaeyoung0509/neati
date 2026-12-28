//! Stopping what a person confirmed, and nothing else.
//!
//! The confirmation froze a [`LeftoverUnit`]. Right before signalling, the
//! process table is read again and the unit must still be a leftover that may
//! be stopped. Only processes that were shown, and are still the same ones,
//! get `SIGTERM`. There is no forced stop: a process that stays is reported.

use std::collections::HashSet;
use std::time::Duration;

use super::rule::{find, LeftoverUnit, ObservedProcess, ProcessIdentity};

const CHECK_INTERVAL: Duration = Duration::from_millis(500);
const CHECKS: usize = 10;

/// The driven port to the running processes.
pub trait ProcessTable: Send + Sync {
    fn observe(&self) -> Result<Vec<ObservedProcess>, String>;
    /// Asks a process to exit. Never forces.
    fn request_stop(&self, pid: u32) -> Result<(), String>;
    fn pause(&self, duration: Duration);
    fn own_pid(&self) -> u32;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopOutcome {
    Stopped,
    /// It had exited before anything was signalled.
    AlreadyGone,
    /// It is no longer what was shown, so nothing was signalled.
    Changed,
    /// It was asked to exit and this many of its processes remain.
    StillRunning {
        remaining: usize,
    },
}

pub fn stop_unit(shown: &LeftoverUnit, table: &dyn ProcessTable) -> Result<StopOutcome, String> {
    let now = table.observe()?;
    if remaining(shown, &now) == 0 {
        return Ok(StopOutcome::AlreadyGone);
    }
    let units = find(&now, table.own_pid());
    let Some(current) = units
        .iter()
        .find(|unit| unit.top == shown.top && unit.hold.is_none())
    else {
        return Ok(StopOutcome::Changed);
    };
    let may_signal: HashSet<&ProcessIdentity> = current.signalled.iter().collect();
    let mut refused = None;
    for process in shown
        .signalled
        .iter()
        .filter(|process| may_signal.contains(process))
    {
        // One refusal must not leave the rest of the unit half stopped.
        if let Err(error) = table.request_stop(process.pid) {
            refused = Some(error);
        }
    }
    let mut left = 0;
    for _ in 0..CHECKS {
        table.pause(CHECK_INTERVAL);
        left = remaining(shown, &table.observe()?);
        if left == 0 {
            return Ok(StopOutcome::Stopped);
        }
    }
    match refused {
        Some(error) => Err(error),
        None => Ok(StopOutcome::StillRunning { remaining: left }),
    }
}

/// How many shown processes still run. The executable is left out: a process
/// that replaced its program with `exec` keeps its pid and start time, and it
/// has not exited. Signalling still needs the whole identity.
fn remaining(shown: &LeftoverUnit, now: &[ObservedProcess]) -> usize {
    let running: HashSet<(u32, u64)> = now
        .iter()
        .map(|process| (process.pid, process.started_at))
        .collect();
    shown
        .members
        .iter()
        .filter(|member| running.contains(&(member.pid, member.started_at)))
        .count()
}

#[cfg(test)]
#[path = "stop_tests.rs"]
mod tests;
