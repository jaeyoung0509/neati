//! Native subprocess execution with a bounded lifecycle.
//!
//! Every child runs in its own process group on POSIX and its own Job Object on
//! Windows, so a timeout or a dropped future terminates the whole tree rather
//! than the direct child alone. Output capture is capped and the pipes are
//! drained concurrently with the wait, so a chatty child cannot deadlock on a
//! full pipe.
//!
//! The caller keeps ownership of *what* to run and *why*: this module knows how
//! to launch and stop a process, never which tool is trustworthy.

use std::io::Read;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::os::unix::process::CommandExt;

/// Records where a subprocess failure is reported.
///
/// The platform layer owns the failure, and the desktop owns the log, so the
/// sink is installed once by the composition root instead of this crate
/// depending on the application's diagnostics module.
static ERROR_SINK: std::sync::OnceLock<fn(&str)> = std::sync::OnceLock::new();

/// Installs the process-wide failure sink. Later calls are ignored, so the
/// first registration at startup is the one that counts.
pub fn set_error_sink(sink: fn(&str)) {
    let _ = ERROR_SINK.set(sink);
}

fn log_subprocess_error(message: &str) {
    if let Some(sink) = ERROR_SINK.get() {
        sink(message);
    }
}

/// Bytes of `stdout` and of `stderr` one child may hand back.
///
/// Capture is capped so a chatty child cannot exhaust memory. A caller that
/// needs all of an answer asks with [`run_for_whole_output`], which refuses one
/// that was cut.
pub const MAX_CAPTURE_BYTES: usize = 1024 * 1024;

#[derive(Debug)]
pub enum SubprocessError {
    Timeout(String, Duration),
    SpawnFailed(String, std::io::Error),
    WaitFailed(String, std::io::Error),
    Cancelled(String),
    /// The child ended, but not everything it wrote could be read. This is the
    /// part that was: it can prove that something is there, never that nothing
    /// is.
    Incomplete(String, Box<Output>),
}

impl std::fmt::Display for SubprocessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Timeout(cmd, dur) => write!(f, "Command `{cmd}` timed out after {dur:?}"),
            Self::SpawnFailed(cmd, err) => write!(f, "Failed to spawn `{cmd}`: {err}"),
            Self::WaitFailed(cmd, err) => write!(f, "Failed to wait on `{cmd}`: {err}"),
            Self::Cancelled(cmd) => write!(f, "Command `{cmd}` was cancelled"),
            Self::Incomplete(cmd, _) => {
                write!(f, "Command `{cmd}` answered more than neati could read")
            }
        }
    }
}

impl std::error::Error for SubprocessError {}

#[cfg(target_os = "windows")]
pub fn configure_background_command(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(target_os = "windows"))]
pub fn configure_background_command(_command: &mut Command) {}

/// Starts `command` in a folder no project controls, unless the caller chose
/// one.
///
/// A child inherits neati's working directory, and the command line runs in
/// whatever folder the person is in. Package managers and coding agents read
/// project configuration from there, which can name programs and folders, so an
/// inspection would run what a repository wrote. Every bounded child gets this;
/// a caller that spawns one itself applies it too.
pub fn leave_working_directory(command: &mut Command) {
    if command.get_current_dir().is_none() {
        command.current_dir(neutral_directory());
    }
}

#[cfg(not(windows))]
fn neutral_directory() -> std::path::PathBuf {
    std::path::PathBuf::from("/")
}

#[cfg(windows)]
fn neutral_directory() -> std::path::PathBuf {
    std::env::var_os("SystemRoot")
        .map(std::path::PathBuf::from)
        .filter(|root| root.is_absolute())
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"))
}

/// Longest pause between two looks at a running child.
const MAX_POLL_WAIT: Duration = Duration::from_millis(15);
/// Shortest pause between two looks at a running child.
const MIN_POLL_WAIT: Duration = Duration::from_micros(250);

/// How long to wait before looking at a child again.
///
/// The wait follows the time the child has already taken, so noticing its exit
/// adds about an eighth of its run time and never more than
/// [`MAX_POLL_WAIT`]. A fixed 15 ms wait made a 4 ms `git` call cost 19 ms,
/// which dominated scans that make hundreds of them (#581).
fn next_poll_wait(elapsed: Duration) -> Duration {
    (elapsed / 8).clamp(MIN_POLL_WAIT, MAX_POLL_WAIT)
}

/// Runs a command in an isolated process group or Windows Job Object with a
/// strict timeout and pipe draining to prevent deadlock.
pub fn run_with_timeout(cmd: Command, timeout: Duration) -> Result<Output, SubprocessError> {
    run_with_timeout_cancellable(cmd, timeout, &|| false)
}

/// [`run_with_timeout`] with a caller-owned cancellation signal.
///
/// The signal is checked before spawn and while the child is running. A
/// cancellation terminates and reaps the same owned process tree as a timeout,
/// so a stopped scan cannot leave a provider CLI running in the background.
pub fn run_with_timeout_cancellable(
    cmd: Command,
    timeout: Duration,
    is_cancelled: &dyn Fn() -> bool,
) -> Result<Output, SubprocessError> {
    capture(cmd, timeout, is_cancelled, DRAIN_WAIT).map(|captured| captured.output)
}

/// [`run_with_timeout`] for an answer that counts only when all of it is here,
/// such as the listing that allows a removal. One that was cut at
/// [`MAX_CAPTURE_BYTES`], or broke off, is an error: what is missing could be
/// the one line that forbids it.
pub fn run_for_whole_output(cmd: Command, timeout: Duration) -> Result<Output, SubprocessError> {
    run_for_whole_output_cancellable(cmd, timeout, &|| false)
}

/// [`run_for_whole_output`] with a caller-owned cancellation signal.
pub fn run_for_whole_output_cancellable(
    cmd: Command,
    timeout: Duration,
    is_cancelled: &dyn Fn() -> bool,
) -> Result<Output, SubprocessError> {
    let program = cmd.get_program().to_string_lossy().to_string();
    let captured = capture(cmd, timeout, is_cancelled, WHOLE_DRAIN_WAIT)?;
    if captured.whole {
        Ok(captured.output)
    } else {
        Err(SubprocessError::Incomplete(
            program,
            Box::new(captured.output),
        ))
    }
}

/// How long what an ended child wrote may take to arrive. Another process can
/// hold its pipe open, so there is always a limit.
const DRAIN_WAIT: Duration = Duration::from_millis(200);
/// The same when a part of it is worth nothing. A busy Mac must not turn a
/// whole answer into a broken one.
const WHOLE_DRAIN_WAIT: Duration = Duration::from_secs(3);

struct Captured {
    output: Output,
    /// Both streams were read to their end, and neither was longer than
    /// [`MAX_CAPTURE_BYTES`].
    whole: bool,
}

/// Reads `stream` to its end and hands on at most [`MAX_CAPTURE_BYTES`] of it.
/// Answers whether that was all.
fn hand_on(mut stream: impl Read, to: &mpsc::Sender<Vec<u8>>) -> bool {
    let mut chunk = [0u8; 8192];
    let mut captured = 0usize;
    let mut whole = true;
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => return whole,
            Ok(n) => {
                let keep = n.min(MAX_CAPTURE_BYTES - captured);
                captured += keep;
                whole &= keep == n;
                if keep > 0 && to.send(chunk[..keep].to_vec()).is_err() {
                    return false;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return false,
        }
    }
}

fn capture(
    mut cmd: Command,
    timeout: Duration,
    is_cancelled: &dyn Fn() -> bool,
    drain_wait: Duration,
) -> Result<Captured, SubprocessError> {
    let program = cmd.get_program().to_string_lossy().to_string();
    if is_cancelled() {
        return Err(SubprocessError::Cancelled(program));
    }
    // Callers may construct a Command directly (for example a native picker).
    // Keep all timeout-managed subprocesses headless on Windows.
    configure_background_command(&mut cmd);
    leave_working_directory(&mut cmd);
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    #[cfg(unix)]
    cmd.process_group(0);

    #[cfg(target_os = "windows")]
    let job_handle = unsafe {
        use windows_sys::Win32::System::JobObjects::*;
        let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if !handle.is_null() {
            let info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
                BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION {
                    LimitFlags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                    ..std::mem::zeroed()
                },
                ..std::mem::zeroed()
            };
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
        }
        handle
    };

    let mut child = cmd.spawn().map_err(|e| {
        // The job object was created before the spawn; leaving it open on a
        // failed spawn leaks a kernel handle for every refused launch.
        #[cfg(target_os = "windows")]
        unsafe {
            use windows_sys::Win32::Foundation::CloseHandle;
            if !job_handle.is_null() {
                CloseHandle(job_handle);
            }
        }
        let err = SubprocessError::SpawnFailed(program.clone(), e);
        log_subprocess_error(&err.to_string());
        err
    })?;

    #[cfg(target_os = "windows")]
    unsafe {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        if !job_handle.is_null() {
            AssignProcessToJobObject(job_handle, child.as_raw_handle() as _);
        }
    }

    #[cfg(unix)]
    let pid = child.id() as i32;

    let stdout_stream = child.stdout.take();
    let stderr_stream = child.stderr.take();

    let (tx_out, rx_out) = mpsc::channel::<Vec<u8>>();
    let stdout_handle =
        std::thread::spawn(move || stdout_stream.is_none_or(|stream| hand_on(stream, &tx_out)));

    let (tx_err, rx_err) = mpsc::channel::<Vec<u8>>();
    let stderr_handle =
        std::thread::spawn(move || stderr_stream.is_none_or(|stream| hand_on(stream, &tx_err)));

    // What arrived, and whether it is all of it.
    let drain_stream = |rx: &mpsc::Receiver<Vec<u8>>,
                        handle: std::thread::JoinHandle<bool>,
                        wait: Duration|
     -> (Vec<u8>, bool) {
        let mut collected = Vec::new();
        let deadline = Instant::now() + wait;
        let mut finished = false;

        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(15)) {
                Ok(chunk) => collected.extend_from_slice(&chunk),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    finished = true;
                    break;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }

        while let Ok(chunk) = rx.try_recv() {
            collected.extend_from_slice(&chunk);
        }

        let whole = finished && handle.join().unwrap_or(false);
        (collected, whole)
    };

    // Ends what is left of the child's process tree, then reads the rest.
    let cleanup_and_drain = |wait: Duration| -> (Vec<u8>, Vec<u8>, bool) {
        #[cfg(unix)]
        if pid > 1 {
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
                libc::kill(pid, libc::SIGKILL);
            }
        }

        #[cfg(target_os = "windows")]
        unsafe {
            use windows_sys::Win32::Foundation::CloseHandle;
            use windows_sys::Win32::System::JobObjects::TerminateJobObject;
            if !job_handle.is_null() {
                TerminateJobObject(job_handle, 1);
                CloseHandle(job_handle);
            }
        }

        let (stdout, all_out) = drain_stream(&rx_out, stdout_handle, wait);
        let (stderr, all_err) = drain_stream(&rx_err, stderr_handle, wait);

        (stdout, stderr, all_out && all_err)
    };

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let (stdout, stderr, whole) = cleanup_and_drain(drain_wait);
                return Ok(Captured {
                    output: Output {
                        status,
                        stdout,
                        stderr,
                    },
                    whole,
                });
            }
            Ok(None) => {
                if is_cancelled() {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = cleanup_and_drain(DRAIN_WAIT);
                    return Err(SubprocessError::Cancelled(program.clone()));
                }
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = cleanup_and_drain(DRAIN_WAIT);
                    let err = SubprocessError::Timeout(program.clone(), timeout);
                    log_subprocess_error(&err.to_string());
                    return Err(err);
                }
                std::thread::sleep(next_poll_wait(start.elapsed()));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = cleanup_and_drain(DRAIN_WAIT);
                let err = SubprocessError::WaitFailed(program.clone(), e);
                log_subprocess_error(&err.to_string());
                return Err(err);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    // The fixture file the Windows job-object tests read back through the
    // captured pipe; every other test in this module drives process objects
    // directly, so the import is gated the way its users are.
    #[cfg(target_os = "windows")]
    use std::fs;

    #[test]
    fn the_poll_wait_follows_the_run_time_within_its_bounds() {
        use super::{next_poll_wait, MAX_POLL_WAIT, MIN_POLL_WAIT};
        let millis = std::time::Duration::from_millis;
        assert_eq!(next_poll_wait(millis(0)), MIN_POLL_WAIT);
        assert_eq!(next_poll_wait(millis(8)), millis(1));
        assert_eq!(next_poll_wait(millis(5_000)), MAX_POLL_WAIT);
    }

    /// A project folder must not decide what an inspected tool loads.
    #[cfg(unix)]
    #[test]
    fn a_child_never_inherits_the_working_directory() {
        let inherited = std::env::current_dir().unwrap();
        assert_ne!(inherited, std::path::Path::new("/"));
        let started_in = |command: std::process::Command| {
            let output =
                super::run_with_timeout(command, std::time::Duration::from_secs(5)).unwrap();
            String::from_utf8(output.stdout).unwrap().trim().to_string()
        };
        assert_eq!(started_in(std::process::Command::new("/bin/pwd")), "/");

        let mut chosen = std::process::Command::new("/bin/pwd");
        chosen.current_dir("/usr");
        assert_eq!(started_in(chosen), "/usr");
    }

    #[test]
    fn a_pre_cancelled_command_is_never_spawned() {
        let cmd = std::process::Command::new("provider-that-must-not-run");
        let error =
            super::run_with_timeout_cancellable(cmd, std::time::Duration::from_secs(1), &|| true)
                .unwrap_err();
        assert!(matches!(error, super::SubprocessError::Cancelled(_)));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn background_command_captures_output_without_a_console() {
        let mut cmd = std::process::Command::new("cmd.exe");
        cmd.args(["/D", "/C", "echo hello world"]);
        let output = super::run_with_timeout(cmd, std::time::Duration::from_secs(2)).unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "hello world"
        );
    }

    #[cfg(unix)]
    #[test]
    fn run_with_timeout_captures_output() {
        let mut cmd = std::process::Command::new("echo");
        cmd.arg("hello world");
        let output = super::run_with_timeout(cmd, std::time::Duration::from_secs(2)).unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "hello world"
        );
    }

    #[cfg(unix)]
    #[test]
    fn run_with_timeout_caps_captured_output() {
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "yes x | head -c 2097152"]);
        let output = super::run_with_timeout(cmd, std::time::Duration::from_secs(3)).unwrap();
        assert_eq!(output.stdout.len(), super::MAX_CAPTURE_BYTES);
    }

    /// A listing that stops at a clean line end looks whole, and is not.
    #[cfg(unix)]
    #[test]
    fn an_answer_that_was_cut_is_no_whole_answer() {
        let ask = |bytes: usize| {
            let mut cmd = std::process::Command::new("sh");
            cmd.args(["-c", &format!("yes x | head -c {bytes}")]);
            super::run_for_whole_output(cmd, std::time::Duration::from_secs(10))
        };
        let most = super::MAX_CAPTURE_BYTES;
        assert_eq!(ask(most).unwrap().stdout.len(), most);
        match ask(most + 1) {
            Err(super::SubprocessError::Incomplete(_, part)) => assert_eq!(part.stdout.len(), most),
            other => panic!("{other:?}"),
        }

        let mut warned = std::process::Command::new("sh");
        warned.args(["-c", "echo all; yes x | head -c 2097152 >&2"]);
        assert!(matches!(
            super::run_for_whole_output(warned, std::time::Duration::from_secs(10)),
            Err(super::SubprocessError::Incomplete(..))
        ));
    }

    /// Someone else still writes to the pipe after the child itself is gone.
    #[cfg(unix)]
    #[test]
    fn an_answer_that_never_ends_is_no_whole_answer() {
        use std::os::unix::process::CommandExt;
        let mut cmd = std::process::Command::new("sh");
        // In a group of its own, so ending the child's group does not reach it.
        cmd.args([
            "-c",
            "perl -e 'use POSIX; fork and exit; POSIX::setsid(); sleep 30' & sleep 1; echo part",
        ]);
        cmd.process_group(0);
        let start = std::time::Instant::now();
        let answer = super::run_for_whole_output(cmd, std::time::Duration::from_secs(30));
        assert!(
            matches!(answer, Err(super::SubprocessError::Incomplete(..))),
            "{answer:?}"
        );
        // It takes about 7 seconds. A busy runner may need longer, but not as
        // long as the other one holds on.
        assert!(start.elapsed() < std::time::Duration::from_secs(25));
    }

    #[cfg(unix)]
    #[test]
    fn run_with_timeout_terminates_slow_process() {
        let mut cmd = std::process::Command::new("sleep");
        cmd.arg("2");
        let result = super::run_with_timeout(cmd, std::time::Duration::from_millis(50));
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            super::SubprocessError::Timeout(..)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn cancellation_terminates_and_reaps_the_owned_process_tree() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "sh -c 'sleep 10 >&1' & sleep 10"]);
        let polls = AtomicUsize::new(0);
        let start = std::time::Instant::now();
        let error =
            super::run_with_timeout_cancellable(cmd, std::time::Duration::from_secs(30), &|| {
                polls.fetch_add(1, Ordering::SeqCst) >= 2
            })
            .unwrap_err();

        assert!(matches!(error, super::SubprocessError::Cancelled(_)));
        assert!(
            start.elapsed() < std::time::Duration::from_secs(3),
            "cancellation must not wait for the descendant-held pipe"
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn cancellation_terminates_and_reaps_the_owned_job() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let mut cmd = std::process::Command::new("cmd.exe");
        cmd.args(["/D", "/C", "ping -n 30 127.0.0.1 > nul"]);
        let polls = AtomicUsize::new(0);
        let start = std::time::Instant::now();
        let error =
            super::run_with_timeout_cancellable(cmd, std::time::Duration::from_secs(30), &|| {
                polls.fetch_add(1, Ordering::SeqCst) >= 2
            })
            .unwrap_err();

        assert!(matches!(error, super::SubprocessError::Cancelled(_)));
        assert!(start.elapsed() < std::time::Duration::from_secs(3));
    }

    #[test]
    #[cfg(unix)]
    fn run_with_timeout_terminates_descendant_process_holding_pipe() {
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "sh -c 'sleep 10 >&1' & sleep 10"]);
        let start = std::time::Instant::now();
        let result = super::run_with_timeout(cmd, std::time::Duration::from_millis(150));
        let elapsed = start.elapsed();

        assert!(result.is_err());
        assert!(
            elapsed < std::time::Duration::from_secs(3),
            "Hanged for {elapsed:?} waiting for descendant"
        );
    }

    #[test]
    #[cfg(unix)]
    fn run_with_timeout_terminates_grandchild_when_parent_exits_fast() {
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "sh -c 'sleep 10 >&1' & exit 0"]);
        let start = std::time::Instant::now();
        let result = super::run_with_timeout(cmd, std::time::Duration::from_millis(500));
        let elapsed = start.elapsed();

        assert!(result.is_ok());
        assert!(
            elapsed < std::time::Duration::from_secs(3),
            "Hanged for {elapsed:?} on background grandchild"
        );
    }

    #[test]
    #[cfg(unix)]
    fn run_with_timeout_terminates_even_with_detached_session_holding_pipe() {
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "sh -c '(setsid sleep 10 >&1 &) ; exit 0'"]);
        let start = std::time::Instant::now();
        let result = super::run_with_timeout(cmd, std::time::Duration::from_millis(500));
        let elapsed = start.elapsed();

        assert!(result.is_ok());
        assert!(
            elapsed < std::time::Duration::from_secs(3),
            "Hanged for {elapsed:?} on detached session holding pipe"
        );
    }

    // The tests below execute only on Windows. They exist because the job
    // object ownership (`Win32_System_JobObjects`) that these runners depend on
    // is the only mechanism that terminates a *tree*, and a tree can only be
    // presented by a real Windows process hierarchy: `start /B` detaches a
    // grandchild that inherits the captured pipes, so a runner without job
    // ownership blocks until that grandchild exits on its own.
    #[cfg(target_os = "windows")]
    fn windows_cmd(script: &str) -> std::process::Command {
        let mut command = std::process::Command::new("cmd.exe");
        command.args(["/D", "/C", script]);
        command
    }

    /// A detached grandchild outlives its parent and holds the captured stdout
    /// pipe. Terminating the job object is what lets the drain finish.
    #[cfg(target_os = "windows")]
    #[test]
    fn windows_job_object_terminates_a_tree_that_outlives_its_parent() {
        let start = std::time::Instant::now();
        let result = super::run_with_timeout(
            windows_cmd("start /B ping -n 30 127.0.0.1 & exit 0"),
            std::time::Duration::from_millis(1_500),
        );
        let elapsed = start.elapsed();
        assert!(result.is_ok(), "{:?}", result.err());
        assert!(
            elapsed < std::time::Duration::from_secs(10),
            "Hanged for {elapsed:?} on a detached grandchild holding the pipe"
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_job_object_terminates_the_tree_on_timeout() {
        let start = std::time::Instant::now();
        let result = super::run_with_timeout(
            windows_cmd("start /B ping -n 30 127.0.0.1 & ping -n 30 127.0.0.1"),
            std::time::Duration::from_millis(300),
        );
        let elapsed = start.elapsed();
        assert!(matches!(result, Err(super::SubprocessError::Timeout(..))));
        assert!(
            elapsed < std::time::Duration::from_secs(10),
            "Hanged for {elapsed:?} during timeout cleanup"
        );

        // Every owned handle is released, so a follow-up collection starts
        // immediately instead of waiting on a leaked job object.
        let output = super::run_with_timeout(
            windows_cmd("echo reused"),
            std::time::Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "reused");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_run_caps_captured_output() {
        // ~2 MiB of stdout against the 1 MiB capture limit. `type` streams the
        // file at C speed, so the cap is exercised without a slow shell loop.
        let directory = tempfile::tempdir().unwrap();
        let block = b"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\r\n";
        let mut payload = Vec::with_capacity(super::MAX_CAPTURE_BYTES * 2);
        while payload.len() < super::MAX_CAPTURE_BYTES * 2 {
            payload.extend_from_slice(block);
        }
        let big = directory.path().join("big.txt");
        fs::write(&big, &payload).unwrap();

        let mut command = std::process::Command::new("cmd.exe");
        command.args(["/D", "/C", "type"]).arg(&big);
        let output = super::run_with_timeout(command, std::time::Duration::from_secs(30)).unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout.len(), super::MAX_CAPTURE_BYTES);
    }
}
