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

use tokio::io::AsyncReadExt;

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
/// Capture is capped so a chatty child cannot exhaust memory, and an answer
/// that reaches the cap may have been cut short: a caller that needs a complete
/// listing has to compare against this value instead of reading a truncated one
/// as complete.
pub const MAX_CAPTURE_BYTES: usize = 1024 * 1024;
/// Bounded pipe cleanup after the child lifecycle ends (termination + drain).
const PIPE_CLEANUP_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub enum SubprocessError {
    Timeout(String, Duration),
    SpawnFailed(String, std::io::Error),
    WaitFailed(String, std::io::Error),
    Cancelled(String),
}

impl std::fmt::Display for SubprocessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Timeout(cmd, dur) => write!(f, "Command `{cmd}` timed out after {dur:?}"),
            Self::SpawnFailed(cmd, err) => write!(f, "Failed to spawn `{cmd}`: {err}"),
            Self::WaitFailed(cmd, err) => write!(f, "Failed to wait on `{cmd}`: {err}"),
            Self::Cancelled(cmd) => write!(f, "Command `{cmd}` was cancelled"),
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
    mut cmd: Command,
    timeout: Duration,
    is_cancelled: &dyn Fn() -> bool,
) -> Result<Output, SubprocessError> {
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

    let mut stdout_stream = child.stdout.take();
    let mut stderr_stream = child.stderr.take();

    let (tx_out, rx_out) = mpsc::channel::<Vec<u8>>();
    let stdout_handle = std::thread::spawn(move || {
        if let Some(mut stream) = stdout_stream.take() {
            let mut chunk = [0u8; 8192];
            let mut captured = 0usize;
            loop {
                match stream.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        let keep = n.min(MAX_CAPTURE_BYTES.saturating_sub(captured));
                        captured = captured.saturating_add(keep);
                        if keep > 0 && tx_out.send(chunk[..keep].to_vec()).is_err() {
                            break;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        }
    });

    let (tx_err, rx_err) = mpsc::channel::<Vec<u8>>();
    let stderr_handle = std::thread::spawn(move || {
        if let Some(mut stream) = stderr_stream.take() {
            let mut chunk = [0u8; 8192];
            let mut captured = 0usize;
            loop {
                match stream.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        let keep = n.min(MAX_CAPTURE_BYTES.saturating_sub(captured));
                        captured = captured.saturating_add(keep);
                        if keep > 0 && tx_err.send(chunk[..keep].to_vec()).is_err() {
                            break;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        }
    });

    let drain_stream = |rx: &mpsc::Receiver<Vec<u8>>,
                        handle: std::thread::JoinHandle<()>,
                        timeout_dur: Duration|
     -> Vec<u8> {
        let mut collected = Vec::new();
        let deadline = Instant::now() + timeout_dur;
        let mut finished = false;

        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(15)) {
                Ok(chunk) => {
                    let remaining = MAX_CAPTURE_BYTES.saturating_sub(collected.len());
                    collected.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    finished = true;
                    break;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }

        while let Ok(chunk) = rx.try_recv() {
            let remaining = MAX_CAPTURE_BYTES.saturating_sub(collected.len());
            collected.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
        }

        if finished {
            let _ = handle.join();
        }

        collected
    };

    let cleanup_and_drain = |_kill_tree: bool| -> (Vec<u8>, Vec<u8>) {
        #[cfg(unix)]
        if _kill_tree && pid > 1 {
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
                if _kill_tree {
                    TerminateJobObject(job_handle, 1);
                }
                CloseHandle(job_handle);
            }
        }

        let stdout = drain_stream(&rx_out, stdout_handle, Duration::from_millis(200));
        let stderr = drain_stream(&rx_err, stderr_handle, Duration::from_millis(200));

        (stdout, stderr)
    };

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let (stdout, stderr) = cleanup_and_drain(true);
                return Ok(Output {
                    status,
                    stdout,
                    stderr,
                });
            }
            Ok(None) => {
                if is_cancelled() {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = cleanup_and_drain(true);
                    return Err(SubprocessError::Cancelled(program.clone()));
                }
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = cleanup_and_drain(true);
                    let err = SubprocessError::Timeout(program.clone(), timeout);
                    log_subprocess_error(&err.to_string());
                    return Err(err);
                }
                std::thread::sleep(next_poll_wait(start.elapsed()));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = cleanup_and_drain(true);
                let err = SubprocessError::WaitFailed(program.clone(), e);
                log_subprocess_error(&err.to_string());
                return Err(err);
            }
        }
    }
}

/// Async subprocess runner for high-frequency collector paths.
///
/// Uses the existing Tauri async runtime; never creates a runtime per request.
/// Async child waiting plus concurrent stdout/stderr draining replace the
/// per-pipe OS threads and `try_wait` poll loop of the synchronous
/// runner. Capture byte limits, Unix process-group cleanup, Windows Job Object
/// ownership, error redaction, exit-status mapping, and UTF-8 handling match
/// the synchronous runner.
///
/// The overall `timeout` covers the full child lifecycle including termination
/// and bounded pipe cleanup. Cancellation (dropping the future or an enclosing
/// timeout) terminates and reaps owned children via the drop guard and releases
/// the caller's execution-budget permit through normal drop semantics.
/// Dropping alone is best-effort for descendants that outlive the direct
/// child; the timeout path always performs process-tree termination.
///
/// Synchronous native callers keep using [`run_with_timeout`]; migrate paths
/// incrementally without `block_on` inside executor callbacks.
pub async fn run_with_timeout_async(
    mut cmd: Command,
    timeout: Duration,
) -> Result<Output, SubprocessError> {
    use tokio::time::timeout as tokio_timeout;

    let program = cmd.get_program().to_string_lossy().to_string();
    configure_background_command(&mut cmd);
    leave_working_directory(&mut cmd);
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    #[cfg(unix)]
    cmd.process_group(0);

    let mut tokio_cmd = tokio::process::Command::from(cmd);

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

    let child = tokio_cmd.spawn().map_err(|e| {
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
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        if !job_handle.is_null() {
            // `tokio::process::Child` exposes the owned process handle via the
            // inherent `raw_handle()` method on Windows (`None` once reaped).
            if let Some(raw) = child.raw_handle() {
                AssignProcessToJobObject(job_handle, raw);
            }
        }
    }

    #[cfg(unix)]
    let pid = child.id().map(|id| id as i32).unwrap_or(-1);

    // Best-effort tree termination shared by the timeout path and the drop
    // guard. Dropping a future or timing out an await alone never proves
    // descendants were terminated; this explicitly kills the process group or
    // job object.
    #[cfg(unix)]
    let kill_tree = |pid: i32| {
        if pid > 1 {
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
                libc::kill(pid, libc::SIGKILL);
            }
        }
    };
    #[cfg(target_os = "windows")]
    let kill_tree = |_: i32| unsafe {
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;
        if !job_handle.is_null() {
            TerminateJobObject(job_handle, 1);
        }
    };
    #[cfg(not(any(unix, target_os = "windows")))]
    let kill_tree = |_: i32| {};

    struct ChildGuard {
        child: Option<tokio::process::Child>,
        #[cfg(unix)]
        pid: i32,
        #[cfg(target_os = "windows")]
        job_handle: isize,
    }
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            if let Some(mut child) = self.child.take() {
                // Best-effort: terminate the tree, then detach. The timeout
                // path below always reaps explicitly; this covers futures
                // dropped by their callers (cancellation).
                #[cfg(unix)]
                {
                    let pid = self.pid;
                    if pid > 1 {
                        unsafe {
                            libc::kill(-pid, libc::SIGKILL);
                            libc::kill(pid, libc::SIGKILL);
                        }
                    }
                }
                #[cfg(target_os = "windows")]
                unsafe {
                    use windows_sys::Win32::System::JobObjects::TerminateJobObject;
                    if self.job_handle != 0 {
                        TerminateJobObject(self.job_handle as _, 1);
                    }
                }
                let _ = child.start_kill();
            }
            #[cfg(target_os = "windows")]
            unsafe {
                use windows_sys::Win32::Foundation::CloseHandle;
                if self.job_handle != 0 {
                    CloseHandle(self.job_handle as _);
                }
            }
        }
    }

    let mut guard = ChildGuard {
        child: Some(child),
        #[cfg(unix)]
        pid,
        #[cfg(target_os = "windows")]
        job_handle: job_handle as isize,
    };

    async fn drain_pipe(mut pipe: impl tokio::io::AsyncRead + Unpin) -> Vec<u8> {
        let mut collected = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            match pipe.read(&mut chunk).await {
                Ok(0) => break,
                Ok(n) => {
                    // Retain the capture limit; keep draining excess without
                    // retaining so a full pipe cannot deadlock the child.
                    let remaining = MAX_CAPTURE_BYTES.saturating_sub(collected.len());
                    collected.extend_from_slice(&chunk[..n.min(remaining)]);
                }
                Err(_) => break,
            }
        }
        collected
    }

    let child_ref = guard.child.as_mut().expect("child present");
    let stdout = child_ref.stdout.take();
    let stderr = child_ref.stderr.take();
    let mut stdout_task = tokio::spawn(async move {
        match stdout {
            Some(pipe) => drain_pipe(pipe).await,
            None => Vec::new(),
        }
    });
    let mut stderr_task = tokio::spawn(async move {
        match stderr {
            Some(pipe) => drain_pipe(pipe).await,
            None => Vec::new(),
        }
    });

    let child_ref = guard.child.as_mut().expect("child present");
    let wait_result = tokio_timeout(timeout, child_ref.wait()).await;
    let status = match wait_result {
        Ok(Ok(status)) => {
            // Even after a clean exit, background descendants may hold pipes
            // open; terminate the tree best-effort before the bounded drain so
            // collection cannot hang on an inherited pipe.
            #[cfg(unix)]
            kill_tree(pid);
            #[cfg(target_os = "windows")]
            kill_tree(0);
            status
        }
        Ok(Err(e)) => {
            let mut child = guard.child.take().expect("child present");
            let _ = child.kill().await;
            let _ = child.wait().await;
            #[cfg(unix)]
            kill_tree(pid);
            #[cfg(target_os = "windows")]
            kill_tree(0);
            let _ = tokio_timeout(PIPE_CLEANUP_TIMEOUT, async {
                let _ = tokio::join!(&mut stdout_task, &mut stderr_task);
            })
            .await;
            stdout_task.abort();
            stderr_task.abort();
            #[cfg(target_os = "windows")]
            unsafe {
                use windows_sys::Win32::Foundation::CloseHandle;
                if !job_handle.is_null() {
                    CloseHandle(job_handle);
                }
                guard.job_handle = 0;
            }
            let err = SubprocessError::WaitFailed(program.clone(), e);
            log_subprocess_error(&err.to_string());
            return Err(err);
        }
        Err(_) => {
            // Deadline covers termination plus bounded pipe cleanup.
            let mut child = guard.child.take().expect("child present");
            let _ = child.kill().await;
            let _ = tokio_timeout(PIPE_CLEANUP_TIMEOUT, child.wait()).await;
            #[cfg(unix)]
            kill_tree(pid);
            #[cfg(target_os = "windows")]
            kill_tree(0);
            let _ = tokio_timeout(PIPE_CLEANUP_TIMEOUT, async {
                let _ = tokio::join!(&mut stdout_task, &mut stderr_task);
            })
            .await;
            stdout_task.abort();
            stderr_task.abort();
            #[cfg(target_os = "windows")]
            unsafe {
                use windows_sys::Win32::Foundation::CloseHandle;
                if !job_handle.is_null() {
                    CloseHandle(job_handle);
                }
                guard.job_handle = 0;
            }
            let err = SubprocessError::Timeout(program.clone(), timeout);
            log_subprocess_error(&err.to_string());
            return Err(err);
        }
    };

    // Bounded drain; descendants killed above must release pipes promptly.
    let (stdout, stderr) = match tokio_timeout(PIPE_CLEANUP_TIMEOUT, async {
        tokio::join!(&mut stdout_task, &mut stderr_task)
    })
    .await
    {
        Ok((Ok(stdout), Ok(stderr))) => (stdout, stderr),
        _ => {
            stdout_task.abort();
            stderr_task.abort();
            // Child already reaped via `wait` above; detach the guard without
            // re-killing.
            let _ = guard.child.take();
            #[cfg(target_os = "windows")]
            unsafe {
                use windows_sys::Win32::Foundation::CloseHandle;
                if !job_handle.is_null() {
                    CloseHandle(job_handle);
                }
                guard.job_handle = 0;
            }
            (Vec::new(), Vec::new())
        }
    };
    // Child reaped; detach without re-killing and close the job handle.
    let _ = guard.child.take();
    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::Foundation::CloseHandle;
        if !job_handle.is_null() {
            CloseHandle(job_handle);
        }
        guard.job_handle = 0;
    }

    Ok(Output {
        status,
        stdout,
        stderr,
    })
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

    #[cfg(target_os = "windows")]
    #[tokio::test]
    async fn async_command_captures_output_without_a_console() {
        let mut cmd = std::process::Command::new("cmd.exe");
        cmd.args(["/D", "/C", "echo hello world"]);
        let output = super::run_with_timeout_async(cmd, std::time::Duration::from_secs(5))
            .await
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "hello world"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn async_run_captures_output() {
        let mut cmd = std::process::Command::new("echo");
        cmd.arg("hello world");
        let output = super::run_with_timeout_async(cmd, std::time::Duration::from_secs(5))
            .await
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "hello world"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn async_run_caps_both_pipes_without_deadlock() {
        let mut cmd = std::process::Command::new("sh");
        cmd.args([
            "-c",
            "yes out | head -c 1572864; yes err | head -c 1572864 1>&2",
        ]);
        let output = super::run_with_timeout_async(cmd, std::time::Duration::from_secs(10))
            .await
            .unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout.len(), super::MAX_CAPTURE_BYTES);
        assert_eq!(output.stderr.len(), super::MAX_CAPTURE_BYTES);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn async_run_reports_nonzero_exit() {
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "exit 3"]);
        let output = super::run_with_timeout_async(cmd, std::time::Duration::from_secs(5))
            .await
            .unwrap();
        assert_eq!(output.status.code(), Some(3));
    }

    #[tokio::test]
    async fn async_run_reports_spawn_failure() {
        let cmd = std::process::Command::new("neati-definitely-missing-binary-xyz");
        let result = super::run_with_timeout_async(cmd, std::time::Duration::from_secs(5)).await;
        assert!(matches!(
            result.unwrap_err(),
            super::SubprocessError::SpawnFailed(..)
        ));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn async_run_terminates_slow_process_and_reaps() {
        let mut cmd = std::process::Command::new("sleep");
        cmd.arg("30");
        let start = std::time::Instant::now();
        let result =
            super::run_with_timeout_async(cmd, std::time::Duration::from_millis(100)).await;
        let elapsed = start.elapsed();
        assert!(matches!(
            result.unwrap_err(),
            super::SubprocessError::Timeout(..)
        ));
        assert!(
            elapsed < std::time::Duration::from_secs(5),
            "Hanged for {elapsed:?} on timeout cleanup"
        );
        // Permit-style reuse: the runner releases all ownership on timeout so
        // a follow-up collection can start immediately.
        let mut cmd = std::process::Command::new("echo");
        cmd.arg("reused");
        let output = super::run_with_timeout_async(cmd, std::time::Duration::from_secs(5))
            .await
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "reused");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn async_run_terminates_descendant_holding_pipe() {
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "sh -c 'sleep 10 >&1' & sleep 10"]);
        let start = std::time::Instant::now();
        let result =
            super::run_with_timeout_async(cmd, std::time::Duration::from_millis(200)).await;
        let elapsed = start.elapsed();
        assert!(result.is_err());
        assert!(
            elapsed < std::time::Duration::from_secs(5),
            "Hanged for {elapsed:?} waiting for descendant"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn async_run_terminates_grandchild_when_parent_exits_fast() {
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "sh -c 'sleep 10 >&1' & exit 0"]);
        let start = std::time::Instant::now();
        let result =
            super::run_with_timeout_async(cmd, std::time::Duration::from_millis(500)).await;
        let elapsed = start.elapsed();
        assert!(result.is_ok());
        assert!(
            elapsed < std::time::Duration::from_secs(5),
            "Hanged for {elapsed:?} on background grandchild"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn async_run_terminates_even_with_detached_session_holding_pipe() {
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "sh -c '(setsid sleep 10 >&1 &) ; exit 0'"]);
        let start = std::time::Instant::now();
        let result =
            super::run_with_timeout_async(cmd, std::time::Duration::from_millis(500)).await;
        let elapsed = start.elapsed();
        assert!(result.is_ok());
        assert!(
            elapsed < std::time::Duration::from_secs(5),
            "Hanged for {elapsed:?} on detached session holding pipe"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn async_run_cancellation_does_not_hang_caller() {
        let mut cmd = std::process::Command::new("sleep");
        cmd.arg("30");
        let handle = tokio::spawn(async move {
            super::run_with_timeout_async(cmd, std::time::Duration::from_secs(30)).await
        });
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        handle.abort();
        // Aborting (cancellation) resolves promptly; the drop guard performs
        // best-effort tree termination while the timeout path reaps explicitly.
        let completed = tokio::time::timeout(std::time::Duration::from_secs(5), handle).await;
        assert!(completed.is_err() || completed.unwrap().is_err());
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

    #[cfg(target_os = "windows")]
    #[tokio::test]
    async fn windows_async_job_object_terminates_the_tree_without_hanging_the_caller() {
        let start = std::time::Instant::now();
        let result = super::run_with_timeout_async(
            windows_cmd("start /B ping -n 30 127.0.0.1 & ping -n 30 127.0.0.1"),
            std::time::Duration::from_millis(300),
        )
        .await;
        let elapsed = start.elapsed();
        assert!(matches!(result, Err(super::SubprocessError::Timeout(..))));
        assert!(
            elapsed < std::time::Duration::from_secs(10),
            "Hanged for {elapsed:?} during timeout cleanup"
        );
    }
}
