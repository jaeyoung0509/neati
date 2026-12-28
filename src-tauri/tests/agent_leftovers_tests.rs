//! The native process table against real processes this test starts.
//!
//! The process under test is this test binary itself, running the ignored
//! helper below: macOS hides the environment of its own programs such as
//! `/bin/sleep`. Only processes started here are ever looked at or signalled.
#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use neati_lib::agent_leftovers::{
    rule, stop_unit, LeftoverUnit, NativeProcessTable, ObservedProcess, ProcessTable, StartedAs,
    StopOutcome,
};
use neati_platform::{PathFlavor, PlatformEnvironment};

fn table() -> NativeProcessTable {
    NativeProcessTable::new(Arc::new(
        PlatformEnvironment::simulated(PathFlavor::Posix).with_home("/Users/nobody"),
    ))
}

/// A process number that belonged to a process that has exited.
fn ended_pid() -> u32 {
    let mut child = Command::new("/usr/bin/true").spawn().expect("true starts");
    let pid = child.id();
    child.wait().expect("true exits");
    pid
}

/// Starts the helper as a finished session would leave it: marked, without a
/// terminal, and adopted by launchd because the shell that started it is gone.
fn leave_behind(folder: &Path, session_pid: u32) -> u32 {
    let output = Command::new("/usr/bin/perl")
        .args([
            "-MPOSIX",
            "-e",
            "my $pid = fork; if ($pid) { print $pid; exit 0 } POSIX::setsid(); \
             open STDOUT, '>', '/dev/null'; open STDERR, '>', '/dev/null'; exec @ARGV;",
        ])
        .arg(std::env::current_exe().expect("this test binary"))
        .args(["--ignored", "--exact", "helper_that_outlives_its_session"])
        .current_dir(folder)
        .stdin(Stdio::null())
        .env("CLAUDECODE", "1")
        .env("CLAUDE_CODE_SESSION_ID", "neati-test")
        .env("CLAUDE_CODE_CHILD_SESSION", "1")
        .env("CLAUDE_PID", session_pid.to_string())
        .output()
        .expect("the helper starts");
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .expect("the helper's pid")
}

/// The leftover once it runs the helper. It starts as the system's `perl`,
/// which some machines list too, with the environment readable.
fn unit_of(table: &NativeProcessTable, pid: u32) -> Option<LeftoverUnit> {
    let helper = std::env::current_exe().ok();
    for _ in 0..40 {
        let units = rule::find(&table.observe().expect("a process table"), table.own_pid());
        if let Some(unit) = units
            .into_iter()
            .find(|unit| unit.top.pid == pid && unit.top.executable == helper)
        {
            return Some(unit);
        }
        table.pause(Duration::from_millis(100));
    }
    None
}

/// The process table once `pid` runs the helper. Until then it is the system's
/// `perl`, whose environment macOS hides.
fn observed_with_marks(table: &NativeProcessTable, pid: u32) -> Option<Vec<ObservedProcess>> {
    for _ in 0..40 {
        let observed = table.observe().expect("a process table");
        if observed
            .iter()
            .any(|process| process.pid == pid && process.marks.in_session)
        {
            return Some(observed);
        }
        table.pause(Duration::from_millis(100));
    }
    None
}

#[test]
#[ignore = "started by the other tests as the leftover; ends by itself"]
fn helper_that_outlives_its_session() {
    std::thread::sleep(Duration::from_secs(30));
}

#[test]
fn a_real_leftover_is_found_and_stopped() {
    let folder = tempfile::tempdir().expect("temporary folder");
    let table = table();
    let pid = leave_behind(folder.path(), ended_pid());

    let unit = unit_of(&table, pid).expect("the leftover is listed");
    assert_eq!(unit.hold, None);
    assert_eq!(unit.started_as, StartedAs::Command);
    assert_eq!(
        unit.working_directory,
        folder.path().canonicalize().ok(),
        "its own folder is reported"
    );
    assert_eq!(stop_unit(&unit, &table), Ok(StopOutcome::Stopped));
    assert_eq!(stop_unit(&unit, &table), Ok(StopOutcome::AlreadyGone));
}

#[test]
fn a_real_process_of_a_running_session_is_not_listed() {
    let folder = tempfile::tempdir().expect("temporary folder");
    let table = table();
    // This test is the running session.
    let pid = leave_behind(folder.path(), std::process::id());

    let observed = observed_with_marks(&table, pid).expect("its marks become readable");
    let units = rule::find(&observed, table.own_pid());
    assert!(units.iter().all(|unit| unit.top.pid != pid));

    table.request_stop(pid).expect("this test's own helper");
}
