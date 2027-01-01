//! Keeping a Mac going with its lid closed (#640).
//!
//! macOS keeps the switch for lid sleep in the kernel, and the kernel does not
//! put it back when the program that turned it ends. So neati never turns it
//! itself: a small guard, the same program started with one argument, turns it
//! and puts it back when neati closes the pipe between them, when neati goes
//! quiet, or when the guard is told to end. Ending the guard by force is the
//! one case left, and neati puts the switch back then.
//!
//! The switch has one place for everyone. Letting go here also lets go for
//! another app that turned it.

/// The argument that makes the app's own program run as the guard.
pub const GUARD_ARGUMENT: &str = "--hold-lid-sleep";

#[cfg(target_os = "macos")]
pub use macos::{let_lid_sleep, run_guard, LidSleepHold};

#[cfg(target_os = "macos")]
mod macos {
    use std::io::{Read, Write};
    use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
    use std::path::Path;
    use std::process::{Child, ChildStdin, Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use super::GUARD_ARGUMENT;

    /// neati renews every few seconds; a silence this long means it hangs.
    const SILENCE: Duration = Duration::from_secs(45);
    /// How often the guard looks whether it was told to end.
    const LOOK: Duration = Duration::from_secs(2);
    const START: Duration = Duration::from_secs(5);
    const END: Duration = Duration::from_secs(2);
    const RENEW: u8 = b'.';
    const HELD: u8 = b'+';

    /// `kPMSetClamshellSleepState` in `IOKit/pwr_mgt/IOPMLibDefs.h`.
    const SET_CLAMSHELL_SLEEP_STATE: u32 = 12;

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOPMFindPowerManagement(main_port: u32) -> u32;
        fn IOConnectCallScalarMethod(
            connection: u32,
            selector: u32,
            input: *const u64,
            input_count: u32,
            output: *mut u64,
            output_count: *mut u32,
        ) -> i32;
        fn IOServiceClose(connection: u32) -> i32;
    }

    /// Turns lid sleep off (`true`) or back on.
    fn keep_going_with_closed_lid(keep: bool) -> Result<(), String> {
        // SAFETY: the connection is checked and closed here, and the one input
        // lives for the whole call; no output is asked for.
        unsafe {
            let connection = IOPMFindPowerManagement(0);
            if connection == 0 {
                return Err("macOS did not open its power settings.".to_owned());
            }
            let input = u64::from(keep);
            let status = IOConnectCallScalarMethod(
                connection,
                SET_CLAMSHELL_SLEEP_STATE,
                &input,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            IOServiceClose(connection);
            match status {
                0 => Ok(()),
                code => Err(format!("macOS refused to change lid sleep ({code:#x}).")),
            }
        }
    }

    /// Puts lid sleep back to what macOS does by itself.
    pub fn let_lid_sleep() -> Result<(), String> {
        keep_going_with_closed_lid(false)
    }

    /// The running guard. Dropping it lets the Mac sleep.
    #[derive(Debug)]
    pub struct LidSleepHold {
        guard: Child,
        pipe: Option<ChildStdin>,
    }

    impl LidSleepHold {
        /// Starts `program` as the guard and waits until it holds.
        pub fn start(program: &Path) -> Result<Self, String> {
            let mut command = Command::new(program);
            command
                .arg(GUARD_ARGUMENT)
                .env_clear()
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            crate::subprocess::leave_working_directory(&mut command);
            let mut guard = command
                .spawn()
                .map_err(|error| format!("The lid guard did not start: {error}"))?;
            let pipe = guard.stdin.take();
            let answer = guard.stdout.take();
            let hold = Self { guard, pipe };
            let holds = answer.is_some_and(|mut answer| {
                let mut said = [0_u8; 1];
                wait_for_input(answer.as_fd(), START) == Input::Ready
                    && answer.read(&mut said).is_ok_and(|read| read == 1)
                    && said[0] == HELD
            });
            match holds {
                true => Ok(hold),
                false => Err("macOS did not let neati hold off lid sleep.".to_owned()),
            }
        }

        /// Says that neati is still there. An error means the guard is gone.
        pub fn renew(&mut self) -> Result<(), String> {
            self.pipe
                .as_mut()
                .ok_or_else(|| "The lid guard has ended.".to_owned())?
                .write_all(&[RENEW])
                .map_err(|error| format!("The lid guard has ended: {error}"))
        }
    }

    impl Drop for LidSleepHold {
        fn drop(&mut self) {
            // The closed pipe is the sign to end; the guard puts sleep back.
            self.pipe = None;
            let until = Instant::now() + END;
            while Instant::now() < until {
                match self.guard.try_wait() {
                    Ok(Some(status)) if status.success() => return,
                    Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                    Ok(Some(_)) | Err(_) => break,
                }
            }
            // It hangs, failed or was ended by force: do its work here.
            let _ = self.guard.kill();
            let _ = self.guard.wait();
            let _ = let_lid_sleep();
        }
    }

    static TOLD_TO_END: AtomicBool = AtomicBool::new(false);

    extern "C" fn note_end(_signal: libc::c_int) {
        TOLD_TO_END.store(true, Ordering::Relaxed);
    }

    /// The guard's whole life. Returns its exit code.
    pub fn run_guard() -> i32 {
        for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            let handler: extern "C" fn(libc::c_int) = note_end;
            // SAFETY: the handler only stores into an atomic.
            unsafe { libc::signal(signal, handler as libc::sighandler_t) };
        }
        let held = guard(
            &std::io::stdin(),
            &mut std::io::stdout(),
            keep_going_with_closed_lid,
            SILENCE,
            || TOLD_TO_END.load(Ordering::Relaxed),
        );
        i32::from(held.is_err())
    }

    /// Holds until `pipe` closes, goes quiet, or `told_to_end`. The switch is
    /// put back on every way out.
    fn guard(
        pipe: &impl AsFd,
        answer: &mut impl Write,
        switch: impl Fn(bool) -> Result<(), String>,
        silence: Duration,
        told_to_end: impl Fn() -> bool,
    ) -> Result<(), String> {
        switch(true)?;
        // neati may be gone already; then the pipe says so below.
        let _ = answer.write_all(&[HELD]).and_then(|()| answer.flush());
        let mut heard = Instant::now();
        while heard.elapsed() < silence && !told_to_end() {
            match wait_for_input(pipe.as_fd(), LOOK.min(silence)) {
                Input::Nothing => continue,
                Input::Broken => break,
                Input::Ready => {}
            }
            if !read_some(pipe.as_fd()) {
                break;
            }
            heard = Instant::now();
            // macOS turns the switch back by itself when a display is
            // unplugged, so each sign of life turns it again.
            if switch(true).is_err() {
                break;
            }
        }
        switch(false)
    }

    #[derive(PartialEq, Eq)]
    enum Input {
        Ready,
        Nothing,
        Broken,
    }

    fn wait_for_input(pipe: BorrowedFd<'_>, longest: Duration) -> Input {
        let mut wait = libc::pollfd {
            fd: pipe.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let longest = i32::try_from(longest.as_millis()).unwrap_or(i32::MAX);
        // SAFETY: one valid entry, and the count says one.
        match unsafe { libc::poll(&mut wait, 1, longest) } {
            0 => Input::Nothing,
            count if count > 0 => Input::Ready,
            _ if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted => {
                Input::Nothing
            }
            _ => Input::Broken,
        }
    }

    /// Empties the pipe a little; `false` once the other end is closed.
    fn read_some(pipe: BorrowedFd<'_>) -> bool {
        let mut signs = [0_u8; 64];
        // SAFETY: the buffer is as long as the call is told.
        unsafe { libc::read(pipe.as_raw_fd(), signs.as_mut_ptr().cast(), signs.len()) > 0 }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::os::unix::net::UnixStream;
        use std::sync::{Arc, Mutex};

        type Turns = Arc<Mutex<Vec<bool>>>;

        fn switch(turns: &Turns) -> impl Fn(bool) -> Result<(), String> + Send + 'static {
            let turns = turns.clone();
            move |keep| {
                turns.lock().unwrap().push(keep);
                Ok(())
            }
        }

        #[test]
        fn a_closed_pipe_puts_sleep_back() {
            let (neati, guarded) = UnixStream::pair().unwrap();
            let turns = Turns::default();
            let turn = switch(&turns);
            let running = std::thread::spawn(move || {
                guard(
                    &guarded,
                    &mut guarded.try_clone().unwrap(),
                    turn,
                    Duration::from_secs(60),
                    || false,
                )
            });
            let mut said = [0_u8; 1];
            (&neati).read_exact(&mut said).unwrap();
            assert_eq!(said[0], HELD);
            (&neati).write_all(&[RENEW]).unwrap();
            drop(neati);
            running.join().unwrap().unwrap();
            let turns = turns.lock().unwrap();
            assert!(turns.len() >= 2, "{turns:?}");
            assert_eq!((turns.first(), turns.last()), (Some(&true), Some(&false)));
        }

        #[test]
        fn a_silent_neati_or_a_sign_to_end_puts_sleep_back() {
            for (silence, told) in [
                (Duration::from_millis(40), false),
                (Duration::from_secs(60), true),
            ] {
                let (_neati, guarded) = UnixStream::pair().unwrap();
                let turns = Turns::default();
                guard(
                    &guarded,
                    &mut std::io::sink(),
                    switch(&turns),
                    silence,
                    || told,
                )
                .unwrap();
                assert_eq!(*turns.lock().unwrap(), [true, false]);
            }
        }

        #[test]
        fn a_refused_switch_holds_nothing_and_says_nothing() {
            let (_neati, guarded) = UnixStream::pair().unwrap();
            let mut said = Vec::new();
            let refused = guard(
                &guarded,
                &mut said,
                |_| Err("no".to_owned()),
                Duration::from_secs(60),
                || false,
            );
            assert!(refused.is_err());
            assert!(said.is_empty());
        }

        /// `cat` answers nothing by itself and ends when its pipe closes;
        /// `true` is gone at once. Neither ever holds.
        #[test]
        fn a_program_that_is_not_the_guard_is_not_taken_for_one() {
            assert!(LidSleepHold::start(Path::new("/usr/bin/true")).is_err());
            assert!(LidSleepHold::start(Path::new("/nowhere/Neati")).is_err());
        }
    }
}
