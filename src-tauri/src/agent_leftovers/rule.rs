//! What counts as a leftover, and what may be stopped.
//!
//! Evidence is the environment Claude Code gives the processes it starts
//! (https://code.claude.com/docs/en/env-vars):
//!
//! - `CLAUDECODE=1` and `CLAUDE_CODE_SESSION_ID` on commands, hooks and stdio
//!   MCP servers. IDE extensions set only the first one, in terminals a person
//!   uses, so both are required.
//! - `CLAUDE_PID`, the session's own process, on commands and hooks. It tells
//!   exactly whether that session ended.
//! - `CLAUDE_PROJECT_DIR` on MCP servers, which have no `CLAUDE_PID`. Such a
//!   server is a leftover only when no running session could own it.
//!
//! macOS hides the environment of its own shells and tools, so a process
//! without marks may still come from the session. It counts as part of a
//! leftover only below a marked process, or as the shell around one.
//!
//! Anything the evidence does not settle is held with a reason, never stopped.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Longer ancestries are treated as unreadable.
const MAX_DEPTH: usize = 64;

/// The marks of a Claude Code session, reduced to what the rule needs. The
/// environment itself is never kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionMarks {
    pub in_session: bool,
    /// `CLAUDE_PID`.
    pub session_pid: Option<u32>,
    /// `CLAUDE_CODE_CHILD_SESSION`: a command or hook, not an MCP server.
    pub child_session: bool,
    /// `CLAUDE_PROJECT_DIR`.
    pub project: Option<PathBuf>,
}

impl SessionMarks {
    /// Reads the marks from `KEY=value` entries and drops everything else.
    pub fn from_environment<'a>(entries: impl IntoIterator<Item = &'a str>) -> Self {
        let mut claude_code = false;
        let mut session_id = false;
        let mut marks = Self::default();
        for entry in entries {
            let Some((key, value)) = entry.split_once('=') else {
                continue;
            };
            match key {
                "CLAUDECODE" => claude_code = value == "1",
                "CLAUDE_CODE_SESSION_ID" => session_id = !value.is_empty(),
                "CLAUDE_CODE_CHILD_SESSION" => marks.child_session = value == "1",
                "CLAUDE_PID" => marks.session_pid = value.parse().ok().filter(|pid| *pid > 1),
                "CLAUDE_PROJECT_DIR" if !value.is_empty() => {
                    marks.project = Some(PathBuf::from(value));
                }
                _ => {}
            }
        }
        if !(claude_code && session_id) {
            return Self::default();
        }
        marks.in_session = true;
        marks
    }
}

/// One process as the rule sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedProcess {
    pub pid: u32,
    pub parent: Option<u32>,
    /// It belongs to the person running neati.
    pub own_user: bool,
    pub started_at: u64,
    pub name: String,
    pub executable: Option<PathBuf>,
    pub working_directory: Option<PathBuf>,
    /// `None` when the terminal could not be read.
    pub has_terminal: Option<bool>,
    pub memory_bytes: u64,
    /// A coding agent's own program.
    pub is_agent: bool,
    /// Claude Code itself. Recognised broadly: a false match only keeps a
    /// process from being stopped.
    pub is_claude: bool,
    pub marks: SessionMarks,
    /// The package or script it runs, when that is safe to show.
    pub runs: Option<String>,
}

/// The facts that must still match before a process is signalled.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProcessIdentity {
    pub pid: u32,
    pub started_at: u64,
    pub executable: Option<PathBuf>,
}

impl ObservedProcess {
    pub fn identity(&self) -> ProcessIdentity {
        ProcessIdentity {
            pid: self.pid,
            started_at: self.started_at,
            executable: self.executable.clone(),
        }
    }

    /// Terminals, shells, neati and system processes are never signalled. A
    /// wrapper shell ends by itself once what it waits for has ended.
    fn may_be_signalled(&self) -> bool {
        self.pid > 1
            && self.own_user
            && self.started_at > 0
            && self.executable.is_some()
            && !crate::process_protection::is_protected_process(
                &self.name,
                Some(&self.name),
                self.executable.as_deref(),
            )
    }

    fn is_shell(&self) -> bool {
        matches!(self.name.as_str(), "sh" | "bash" | "zsh" | "dash" | "fish")
    }

    /// Runs from an application bundle, which a person quits themself. The
    /// `Python.app` inside a Python framework is only an interpreter.
    fn is_app(&self) -> bool {
        let Some(executable) = &self.executable else {
            return false;
        };
        executable
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .take_while(|part| !part.ends_with(".framework"))
            .any(|part| part.ends_with(".app"))
    }
}

/// How the session started it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartedAs {
    /// A command or a hook.
    Command,
    /// Marked by a session but not as a command: a stdio MCP server, or a
    /// command from a Claude Code older than the marks that tell them apart.
    ProbableMcpServer,
}

/// Why a unit is shown but not offered for stopping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// An agent runs inside it and may be working.
    AgentSession,
    /// A running session could still own it.
    SessionMayBeRunning,
    /// It has a terminal, or whether it has one is unknown.
    Terminal,
    /// It is, or contains, an application.
    Application,
    /// It contains neati or another person's process, or nothing in it may be
    /// signalled.
    Protected,
}

/// A leftover: what an ended session started, with everything below it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftoverUnit {
    /// The process launchd adopted. The unit is found again by it, also when
    /// it is a shell that runs something else besides.
    pub top: ProcessIdentity,
    /// Every process in the unit, parents first.
    pub members: Vec<ProcessIdentity>,
    /// The members a stop may signal.
    pub signalled: Vec<ProcessIdentity>,
    pub started_as: StartedAs,
    pub name: String,
    pub runs: Option<String>,
    pub working_directory: Option<PathBuf>,
    pub started_at: u64,
    pub memory_bytes: u64,
    pub hold: Option<Hold>,
}

impl LeftoverUnit {
    /// The process to name it by: the topmost one that belongs to it.
    pub fn pid(&self) -> u32 {
        self.members
            .first()
            .map_or(self.top.pid, |member| member.pid)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Session {
    Ended,
    MayBeRunning,
    Running,
}

/// Finds the leftovers in one process table. Oldest first.
pub fn find(processes: &[ObservedProcess], own_pid: u32) -> Vec<LeftoverUnit> {
    let table = Table::new(processes);
    let mut seen = HashSet::new();
    let mut units: Vec<LeftoverUnit> = processes
        .iter()
        .filter(|process| process.own_user && process.marks.in_session)
        .filter_map(|process| table.top_of(process))
        .filter(|top| seen.insert(top.pid))
        .filter_map(|top| table.unit(top, own_pid))
        .collect();
    units.sort_by_key(|unit| (unit.started_at, unit.pid()));
    units
}

struct Table<'a> {
    processes: &'a [ObservedProcess],
    by_pid: HashMap<u32, &'a ObservedProcess>,
    children: HashMap<u32, Vec<&'a ObservedProcess>>,
}

impl<'a> Table<'a> {
    fn new(processes: &'a [ObservedProcess]) -> Self {
        let mut children: HashMap<u32, Vec<&ObservedProcess>> = HashMap::new();
        for process in processes {
            if let Some(parent) = process.parent {
                children.entry(parent).or_default().push(process);
            }
        }
        Self {
            processes,
            by_pid: processes.iter().map(|item| (item.pid, item)).collect(),
            children,
        }
    }

    /// The process launchd adopted, reached only through what the session
    /// started and the shells that wrapped it. `None` when anything else still
    /// owns the process.
    fn top_of(&self, process: &'a ObservedProcess) -> Option<&'a ObservedProcess> {
        let mut current = process;
        for _ in 0..MAX_DEPTH {
            let parent = current.parent?;
            if parent <= 1 {
                return Some(current);
            }
            let parent = self.by_pid.get(&parent)?;
            if !(parent.marks.in_session || parent.is_shell()) {
                return None;
            }
            current = parent;
        }
        None
    }

    /// `top` and its descendants, parents first.
    fn tree(&self, top: &'a ObservedProcess) -> Vec<&'a ObservedProcess> {
        let mut tree = vec![top];
        let mut seen = HashSet::from([top.pid]);
        let mut next = 0;
        while let Some(process) = tree.get(next).copied() {
            next += 1;
            for child in self.children.get(&process.pid).into_iter().flatten() {
                if seen.insert(child.pid) {
                    tree.push(child);
                }
            }
        }
        tree
    }

    fn unit(&self, top: &'a ObservedProcess, own_pid: u32) -> Option<LeftoverUnit> {
        let tree = self.tree(top);
        let members = of_the_session(&tree);
        // The first marked process says which session the unit came from.
        let origin = members.iter().find(|member| member.marks.in_session)?;
        if self.session_of(origin) == Session::Running {
            // Started in the background by a session that is still open.
            return None;
        }
        let signalled: Vec<ProcessIdentity> = members
            .iter()
            .filter(|member| member.may_be_signalled())
            .map(|member| member.identity())
            .collect();
        // Whatever else runs in the same shell can still hold it.
        let hold = self.hold(&tree, &signalled, own_pid);
        Some(LeftoverUnit {
            top: top.identity(),
            started_as: if origin.marks.child_session || origin.marks.session_pid.is_some() {
                StartedAs::Command
            } else {
                StartedAs::ProbableMcpServer
            },
            name: origin.name.clone(),
            runs: origin.runs.clone(),
            working_directory: origin.working_directory.clone(),
            started_at: members[0].started_at,
            memory_bytes: members.iter().map(|member| member.memory_bytes).sum(),
            members: members.iter().map(|member| member.identity()).collect(),
            signalled,
            hold,
        })
    }

    fn hold(
        &self,
        tree: &[&ObservedProcess],
        signalled: &[ProcessIdentity],
        own_pid: u32,
    ) -> Option<Hold> {
        let any = |test: &dyn Fn(&ObservedProcess) -> bool| tree.iter().any(|item| test(item));
        if any(&|item| item.is_agent || item.is_claude) {
            Some(Hold::AgentSession)
        } else if any(&|item| item.marks.in_session && self.session_of(item) != Session::Ended) {
            Some(Hold::SessionMayBeRunning)
        } else if any(&|item| item.has_terminal != Some(false)) {
            Some(Hold::Terminal)
        } else if any(&ObservedProcess::is_app) {
            Some(Hold::Application)
        } else if signalled.is_empty() || any(&|item| item.pid == own_pid || !item.own_user) {
            Some(Hold::Protected)
        } else {
            None
        }
    }

    fn session_of(&self, process: &ObservedProcess) -> Session {
        if let Some(session_pid) = process.marks.session_pid {
            return match self.by_pid.get(&session_pid) {
                // The session started first; a later start is a reused PID.
                Some(session) if session.started_at <= process.started_at => Session::Running,
                _ => Session::Ended,
            };
        }
        let could_own = |session: &ObservedProcess| {
            session.is_claude
                && session.pid != process.pid
                && session.started_at <= process.started_at
                && may_share_project(
                    process.marks.project.as_deref(),
                    session.working_directory.as_deref(),
                )
        };
        if self.processes.iter().any(could_own) {
            Session::MayBeRunning
        } else {
            Session::Ended
        }
    }
}

/// The part of `tree` a session started: each marked process with everything
/// below it, and the shells around them.
///
/// A shell can run another job as well, such as a person's own server. That job
/// is not part of it, and the shells are not either then: they stay for it.
fn of_the_session<'a>(tree: &[&'a ObservedProcess]) -> Vec<&'a ObservedProcess> {
    let mut started = HashSet::new();
    let mut shells = HashSet::new();
    // Parents come first, so what is above a process is settled already.
    for (index, process) in tree.iter().enumerate() {
        let below =
            |above: &HashSet<u32>| process.parent.is_some_and(|parent| above.contains(&parent));
        let reached = index == 0 || below(&shells);
        if below(&started) || (reached && process.marks.in_session) {
            started.insert(process.pid);
        } else if reached && process.is_shell() {
            shells.insert(process.pid);
        }
    }
    let mut around = HashSet::new();
    for process in tree.iter().rev() {
        let inner = started.contains(&process.pid) || around.contains(&process.pid);
        if let Some(parent) = process
            .parent
            .filter(|parent| inner && shells.contains(parent))
        {
            around.insert(parent);
        }
    }
    let alone = tree.len() == started.len() + around.len();
    tree.iter()
        .filter(|process| {
            started.contains(&process.pid) || (alone && around.contains(&process.pid))
        })
        .copied()
        .collect()
}

/// Unknown folders may match, so an unreadable one never frees a process.
fn may_share_project(project: Option<&Path>, session: Option<&Path>) -> bool {
    match (project, session) {
        (Some(project), Some(session)) => {
            project.starts_with(session) || session.starts_with(project)
        }
        _ => true,
    }
}

#[cfg(test)]
#[path = "rule_tests.rs"]
mod tests;
