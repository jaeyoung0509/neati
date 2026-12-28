//! `neati leftovers`: processes a finished Claude Code session left running.
//!
//! The listing is read-only. `leftovers stop` asks the person at the terminal
//! about each leftover by itself; there is no flag that answers for them, so
//! an agent, a pipe or `--json` never stops anything. `--only` chooses
//! among the leftovers of this run and never reaches another process.

use std::io::IsTerminal;

use neati_core::byte_format::format_bytes;
use serde::Serialize;

use crate::agent_leftovers::{Hold, StartedAs, StopOutcome};
use crate::services::agent_leftovers::{Leftover, LeftoverProcesses, StopReport};

use super::clean::plural;
use super::output::{confirm, print_json};
use super::system::ago;

const NEEDS_A_PERSON: &str =
    "Stopping leftovers needs a person at a terminal. Nothing was stopped.";

/// The person who may approve a stop.
pub trait StopApproval {
    fn can_ask(&self) -> bool;
    /// Asks about this one leftover; `true` only for an explicit yes.
    fn ask(&self, item: &Leftover) -> Result<bool, String>;
}

pub struct TerminalStopApproval;

impl StopApproval for TerminalStopApproval {
    fn can_ask(&self) -> bool {
        std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
    }

    fn ask(&self, item: &Leftover) -> Result<bool, String> {
        confirm(&format!(
            "{}\n  Stop it? Unsaved work in it is lost. [y/N] ",
            row(item)
        ))
    }
}

#[derive(Serialize)]
struct Listing {
    leftovers: Vec<Row>,
}

#[derive(Serialize)]
struct Row {
    pid: u32,
    kind: &'static str,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    runs: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<String>,
    started_at: u64,
    memory_bytes: u64,
    process_count: usize,
    stoppable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    held_because: Option<&'static str>,
}

impl From<&Leftover> for Row {
    fn from(item: &Leftover) -> Self {
        Self {
            pid: item.pid,
            kind: match item.started_as {
                StartedAs::Command => "command",
                StartedAs::ProbableMcpServer => "probable_mcp_server",
            },
            name: item.name.clone(),
            runs: item.runs.clone(),
            folder: item.folder.clone(),
            started_at: item.started_at,
            memory_bytes: item.memory_bytes,
            process_count: item.process_count,
            stoppable: item.id.is_some(),
            held_because: item.hold.map(|hold| match hold {
                Hold::AgentSession => "agent_session",
                Hold::SessionMayBeRunning => "session_may_be_running",
                Hold::Terminal => "terminal",
                Hold::Application => "application",
                Hold::Protected => "protected",
            }),
        }
    }
}

pub fn list(leftovers: &dyn LeftoverProcesses, json: bool) -> Result<i32, String> {
    let found = tauri::async_runtime::block_on(leftovers.list())?;
    if json {
        print_json(
            "leftovers",
            Listing {
                leftovers: found.iter().map(Row::from).collect(),
            },
        )?;
        return Ok(0);
    }
    let (stoppable, held): (Vec<_>, Vec<_>) = found.iter().partition(|item| item.id.is_some());
    if stoppable.is_empty() {
        println!("No finished Claude Code session left a process that neati can stop.");
    } else {
        println!("Left running by Claude Code sessions that ended:");
        print_rows(&stoppable);
    }
    if !held.is_empty() {
        println!("\nNot offered for stopping:");
        print_rows(&held);
    }
    if !stoppable.is_empty() {
        println!("\n`neati leftovers stop` asks about each one; --only PID chooses.");
    }
    Ok(0)
}

pub fn stop(
    leftovers: &dyn LeftoverProcesses,
    approval: &dyn StopApproval,
    only: &[u32],
    json: bool,
) -> Result<i32, String> {
    if json || !approval.can_ask() {
        return Err(NEEDS_A_PERSON.to_string());
    }
    let found = tauri::async_runtime::block_on(leftovers.list())?;
    let chosen = choose(&found, only)?;
    if chosen.is_empty() {
        println!("There is no leftover to stop.");
        return Ok(0);
    }
    let mut done = true;
    for item in chosen {
        let Some(id) = item.id.clone() else { continue };
        if !approval.ask(item)? {
            println!("  pid {:<7} left running", item.pid);
            continue;
        }
        for report in tauri::async_runtime::block_on(leftovers.stop(vec![id]))? {
            let (stopped, text) = describe(&report);
            done &= stopped;
            println!("  pid {:<7} {text}", report.pid);
        }
    }
    Ok(if done { 0 } else { 1 })
}

/// The stoppable leftovers, narrowed to `only`. A PID outside that set refuses
/// the run.
fn choose<'a>(found: &'a [Leftover], only: &[u32]) -> Result<Vec<&'a Leftover>, String> {
    let stoppable = || found.iter().filter(|item| item.id.is_some());
    if let Some(unknown) = only
        .iter()
        .find(|pid| !stoppable().any(|item| item.pid == **pid))
    {
        return Err(format!(
            "{unknown} is not a leftover neati can stop. Nothing was stopped."
        ));
    }
    Ok(stoppable()
        .filter(|item| only.is_empty() || only.contains(&item.pid))
        .collect())
}

fn describe(report: &StopReport) -> (bool, String) {
    match &report.result {
        Ok(StopOutcome::Stopped) => (true, "stopped".to_string()),
        Ok(StopOutcome::AlreadyGone) => (true, "had already exited".to_string()),
        Ok(StopOutcome::Changed) => (
            false,
            "changed since the list was made; not touched".to_string(),
        ),
        Ok(StopOutcome::StillRunning { remaining }) => (
            false,
            format!(
                "was asked to exit, but {remaining} {} still running",
                plural(*remaining as u64, "process is", "processes are")
            ),
        ),
        Err(message) => (false, format!("not stopped: {message}")),
    }
}

fn print_rows(rows: &[&Leftover]) {
    for item in rows {
        println!("{}", row(item));
    }
}

fn row(item: &Leftover) -> String {
    let what = match (&item.runs, item.started_as) {
        (Some(runs), _) => format!("{} {runs}", item.name),
        (None, StartedAs::Command) => item.name.clone(),
        (None, StartedAs::ProbableMcpServer) => format!("{} (probably MCP)", item.name),
    };
    let mut line = format!(
        "  pid {:<7} {what:<32} {:>9} · started {}",
        item.pid,
        format_bytes(item.memory_bytes),
        ago(item.started_at)
    );
    if item.process_count > 1 {
        line.push_str(&format!(" · {} processes", item.process_count));
    }
    if let Some(folder) = &item.folder {
        line.push_str(&format!(" · {folder}"));
    }
    if let Some(hold) = item.hold {
        line.push_str(&format!("\n              {}", reason(hold)));
    }
    // Names and folders are other programs' text: no terminal control.
    line.chars()
        .filter(|character| *character == '\n' || !character.is_control())
        .collect()
}

fn reason(hold: Hold) -> &'static str {
    match hold {
        Hold::AgentSession => "a coding agent runs inside it and may be working",
        Hold::SessionMayBeRunning => "a Claude Code session that is still open may own it",
        Hold::Terminal => "it is attached to a terminal, or neati could not tell",
        Hold::Application => "it is an app; quit it yourself",
        Hold::Protected => "neati never stops this kind of process",
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::services::ports::PortFuture;

    struct Fake {
        found: Vec<Leftover>,
        outcome: StopOutcome,
        stopped: Mutex<Vec<Vec<String>>>,
    }

    impl LeftoverProcesses for Fake {
        fn inside(
            &self,
            _: std::path::PathBuf,
        ) -> PortFuture<'_, Result<crate::services::agent_leftovers::Inside, String>> {
            unreachable!("the command lists every leftover")
        }
        fn list(&self) -> PortFuture<'_, Result<Vec<Leftover>, String>> {
            Box::pin(async { Ok(self.found.clone()) })
        }

        fn stop(&self, ids: Vec<String>) -> PortFuture<'_, Result<Vec<StopReport>, String>> {
            self.stopped.lock().unwrap().push(ids.clone());
            Box::pin(async move {
                Ok(ids
                    .iter()
                    .map(|_| StopReport {
                        pid: 10,
                        result: Ok(self.outcome.clone()),
                    })
                    .collect())
            })
        }
    }

    struct Person {
        present: bool,
        /// The PIDs this person says yes to.
        approves: &'static [u32],
    }

    impl StopApproval for Person {
        fn can_ask(&self) -> bool {
            self.present
        }
        fn ask(&self, item: &Leftover) -> Result<bool, String> {
            Ok(self.approves.contains(&item.pid))
        }
    }

    const YES: Person = Person {
        present: true,
        approves: &[10, 20, 30],
    };

    fn leftover(pid: u32, hold: Option<Hold>) -> Leftover {
        Leftover {
            id: hold.is_none().then(|| format!("id-{pid}")),
            pid,
            started_as: StartedAs::Command,
            name: "node".into(),
            runs: None,
            folder: Some("~/app".into()),
            started_at: 1_000,
            memory_bytes: 2048,
            process_count: 1,
            hold,
        }
    }

    fn fake(outcome: StopOutcome) -> Fake {
        Fake {
            found: vec![
                leftover(10, None),
                leftover(20, None),
                leftover(30, Some(Hold::Terminal)),
            ],
            outcome,
            stopped: Mutex::new(Vec::new()),
        }
    }

    fn stopped(fake: &Fake) -> Vec<Vec<String>> {
        fake.stopped.lock().unwrap().clone()
    }

    #[test]
    fn only_a_present_person_who_says_yes_stops_anything() {
        let fake = fake(StopOutcome::Stopped);
        let absent = Person {
            present: false,
            approves: &[10, 20],
        };
        let declines = Person {
            present: true,
            approves: &[],
        };
        assert_eq!(
            stop(&fake, &absent, &[], false),
            Err(NEEDS_A_PERSON.to_string())
        );
        assert_eq!(
            stop(&fake, &YES, &[], true),
            Err(NEEDS_A_PERSON.to_string())
        );
        assert_eq!(stop(&fake, &declines, &[], false), Ok(0));
        assert!(stopped(&fake).is_empty());

        assert_eq!(stop(&fake, &YES, &[], false), Ok(0));
        assert_eq!(stopped(&fake), [["id-10"], ["id-20"]]);
    }

    #[test]
    fn each_leftover_is_answered_by_itself() {
        let fake = fake(StopOutcome::Stopped);
        let one = Person {
            present: true,
            approves: &[20],
        };
        assert_eq!(stop(&fake, &one, &[], false), Ok(0));
        assert_eq!(stopped(&fake), [["id-20"]]);
    }

    #[test]
    fn only_narrows_the_set_and_refuses_any_other_pid() {
        let fake = fake(StopOutcome::Stopped);
        // 30 is held and 99 is not a leftover at all.
        for pid in [30, 99] {
            assert!(stop(&fake, &YES, &[10, pid], false).is_err());
        }
        assert!(stopped(&fake).is_empty());
        assert_eq!(stop(&fake, &YES, &[20], false), Ok(0));
        assert_eq!(stopped(&fake), [["id-20"]]);
    }

    #[test]
    fn what_was_not_stopped_is_a_failure() {
        for outcome in [
            StopOutcome::Changed,
            StopOutcome::StillRunning { remaining: 1 },
        ] {
            assert_eq!(stop(&fake(outcome), &YES, &[10], false), Ok(1));
        }
        assert_eq!(
            stop(&fake(StopOutcome::AlreadyGone), &YES, &[10], false),
            Ok(0)
        );
    }

    #[test]
    fn a_row_carries_no_terminal_control() {
        let mut item = leftover(10, Some(Hold::Application));
        item.name = "no\u{1b}[2Jde".into();
        let text = row(&item);
        assert!(!text.contains('\u{1b}'));
        assert!(text.contains("quit it yourself"));
    }
}
