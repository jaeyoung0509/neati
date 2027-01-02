use std::path::PathBuf;
use std::sync::Mutex;

use super::super::rule::SessionMarks;
use super::*;

/// A stated process table in which a signalled process exits, unless it is
/// stubborn.
struct FakeTable {
    running: Mutex<Vec<ObservedProcess>>,
    signalled: Mutex<Vec<u32>>,
    stubborn: Vec<u32>,
    refuses: Vec<u32>,
}

impl FakeTable {
    fn new(running: Vec<ObservedProcess>) -> Self {
        Self {
            running: Mutex::new(running),
            signalled: Mutex::new(Vec::new()),
            stubborn: Vec::new(),
            refuses: Vec::new(),
        }
    }

    fn signalled(&self) -> Vec<u32> {
        self.signalled.lock().unwrap().clone()
    }
}

impl ProcessTable for FakeTable {
    fn observe(&self) -> Result<Vec<ObservedProcess>, String> {
        Ok(self.running.lock().unwrap().clone())
    }

    fn request_stop(&self, pid: u32) -> Result<(), String> {
        self.signalled.lock().unwrap().push(pid);
        if self.refuses.contains(&pid) {
            return Err("not permitted".to_string());
        }
        if !self.stubborn.contains(&pid) {
            self.running.lock().unwrap().retain(|item| item.pid != pid);
        }
        Ok(())
    }

    fn pause(&self, _: Duration) {}

    fn own_pid(&self) -> u32 {
        9_000
    }
}

fn process(pid: u32, parent: u32) -> ObservedProcess {
    ObservedProcess {
        pid,
        parent: Some(parent),
        own_user: true,
        started_at: 1_000,
        name: "node".to_string(),
        executable: Some(PathBuf::from("/opt/tools/node")),
        working_directory: None,
        has_terminal: Some(false),
        memory_bytes: 1,
        is_agent: false,
        is_claude: false,
        marks: SessionMarks::default(),
        runs: None,
    }
}

fn leftover(pid: u32) -> ObservedProcess {
    ObservedProcess {
        marks: SessionMarks {
            in_session: true,
            session_pid: Some(700),
            child_session: true,
            project: None,
        },
        ..process(pid, 1)
    }
}

fn shown(processes: &[ObservedProcess]) -> LeftoverUnit {
    let mut units = find(processes, 9_000);
    assert_eq!(units.len(), 1);
    units.remove(0)
}

#[test]
fn stops_the_shown_processes_and_no_other() {
    let running = vec![leftover(10), process(11, 10), leftover(20)];
    let unit = find(&running, 9_000).remove(0);
    let table = FakeTable::new(running);
    assert_eq!(stop_unit(&unit, &table), Ok(StopOutcome::Stopped));
    assert_eq!(table.signalled(), [10, 11]);
}

#[test]
fn another_job_of_the_same_shell_goes_on() {
    let mut shell = process(9, 1);
    shell.name = "zsh".to_string();
    let mut command = leftover(10);
    command.parent = Some(9);
    let other = process(11, 9);
    let running = vec![shell, command, process(12, 10), other];
    let unit = shown(&running);
    let table = FakeTable::new(running);
    assert_eq!(stop_unit(&unit, &table), Ok(StopOutcome::Stopped));
    assert_eq!(table.signalled(), [10, 12]);
    let left: Vec<u32> = table
        .observe()
        .unwrap()
        .iter()
        .map(|item| item.pid)
        .collect();
    assert_eq!(left, [9, 11]);
}

#[test]
fn another_job_that_started_in_the_shell_after_the_question_goes_on() {
    let mut shell = process(9, 1);
    shell.name = "zsh".to_string();
    let mut command = leftover(10);
    command.parent = Some(9);
    let unit = shown(&[shell.clone(), command.clone()]);
    let table = FakeTable::new(vec![shell, command, process(11, 9)]);
    // The shell was shown as part of it and stays for the other job.
    assert_eq!(
        stop_unit(&unit, &table),
        Ok(StopOutcome::StillRunning { remaining: 1 })
    );
    assert_eq!(table.signalled(), [10]);
}

#[test]
fn a_child_that_appeared_after_the_question_is_not_signalled() {
    let unit = shown(&[leftover(10)]);
    let table = FakeTable::new(vec![leftover(10), process(11, 10)]);
    assert_eq!(stop_unit(&unit, &table), Ok(StopOutcome::Stopped));
    assert_eq!(table.signalled(), [10]);
}

#[test]
fn a_reused_pid_is_never_signalled() {
    let unit = shown(&[leftover(10)]);
    let mut other = process(10, 1);
    other.started_at = 2_000;
    let table = FakeTable::new(vec![other]);
    assert_eq!(stop_unit(&unit, &table), Ok(StopOutcome::AlreadyGone));
    assert_eq!(table.signalled(), Vec::<u32>::new());
}

#[test]
fn a_process_that_runs_another_program_now_is_changed_and_not_gone() {
    // `exec` keeps the pid and the start time: it is still running.
    let unit = shown(&[leftover(10)]);
    let mut replaced = leftover(10);
    replaced.executable = Some(PathBuf::from("/opt/tools/other"));
    let table = FakeTable::new(vec![replaced]);
    assert_eq!(stop_unit(&unit, &table), Ok(StopOutcome::Changed));
    assert_eq!(table.signalled(), Vec::<u32>::new());
}

#[test]
fn a_child_that_runs_another_program_now_is_reported_as_remaining() {
    let unit = shown(&[leftover(10), process(11, 10)]);
    let mut replaced = process(11, 10);
    replaced.executable = Some(PathBuf::from("/opt/tools/other"));
    let table = FakeTable::new(vec![leftover(10), replaced]);
    assert_eq!(
        stop_unit(&unit, &table),
        Ok(StopOutcome::StillRunning { remaining: 1 })
    );
    assert_eq!(table.signalled(), [10]);
}

#[test]
fn a_child_whose_pid_was_reused_is_left_alone() {
    let unit = shown(&[leftover(10), process(11, 10)]);
    let mut replacement = process(11, 10);
    replacement.started_at = 2_000;
    let table = FakeTable::new(vec![leftover(10), replacement]);
    assert_eq!(stop_unit(&unit, &table), Ok(StopOutcome::Stopped));
    assert_eq!(table.signalled(), [10]);
}

#[test]
fn a_unit_that_gained_a_terminal_is_refused_as_changed() {
    let unit = shown(&[leftover(10)]);
    let mut child = process(11, 10);
    child.has_terminal = Some(true);
    let table = FakeTable::new(vec![leftover(10), child]);
    assert_eq!(stop_unit(&unit, &table), Ok(StopOutcome::Changed));
    assert_eq!(table.signalled(), Vec::<u32>::new());
}

#[test]
fn a_process_that_ignores_the_request_is_reported_and_not_forced() {
    let unit = shown(&[leftover(10), process(11, 10)]);
    let mut table = FakeTable::new(vec![leftover(10), process(11, 10)]);
    table.stubborn = vec![11];
    assert_eq!(
        stop_unit(&unit, &table),
        Ok(StopOutcome::StillRunning { remaining: 1 })
    );
    assert_eq!(table.signalled(), [10, 11]);
}

#[test]
fn a_refused_signal_is_an_error_after_the_rest_was_asked() {
    let unit = shown(&[leftover(10), process(11, 10)]);
    let mut table = FakeTable::new(vec![leftover(10), process(11, 10)]);
    table.refuses = vec![10];
    assert_eq!(stop_unit(&unit, &table), Err("not permitted".to_string()));
    assert_eq!(table.signalled(), [10, 11]);
}
