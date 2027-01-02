//! The app whose window an agent runs in.

use std::path::PathBuf;

use sysinfo::Pid;

use crate::process_list::outermost_app;

/// A shell in an editor in a helper is a handful of steps; more is a loop.
const MOST_PARENTS: usize = 24;

/// The outermost app among the parents of `pid`, when there is one. A session
/// inside `tmux` has none: its parents end at the server.
pub fn of_process(pid: u32) -> Option<PathBuf> {
    let system = crate::process_list::read(crate::process_list::Detail::Program);
    let mut next = Some(Pid::from_u32(pid));
    let mut found = None;
    for _ in 0..MOST_PARENTS {
        let Some(process) = next.and_then(|pid| system.process(pid)) else {
            break;
        };
        found = process.exe().and_then(outermost_app).or(found);
        next = process.parent();
    }
    found
}
