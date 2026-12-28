//! An installed `cloudflared`, run as a bounded child for one share.
//!
//! neati starts the program the person already has, in the account-less quick
//! tunnel mode, and never installs or updates it. The child gets an empty
//! environment, an empty configuration and no home folder, so neither a
//! `TUNNEL_*` variable nor a `~/.cloudflared` file can turn the share into
//! something else, and no Cloudflare credential is in its reach.
//!
//! Its output is read for two facts, the public host name and that the tunnel
//! connected, and then thrown away. Nothing of it is kept or logged.
//!
//! The child cannot outlive neati. It runs in its own process group beside a
//! small watcher that holds the other end of a pipe from neati. When neati
//! ends for any reason, the pipe closes and the watcher ends the group.

use std::io::Read;
use std::net::SocketAddr;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use tokio::sync::watch;

const DOMAIN: &str = ".trycloudflare.com";
const CONNECTED: &str = "Registered tunnel connection";
/// The longest output line that is looked at.
const MAX_LINE_BYTES: usize = 4 * 1024;
const POLL: Duration = Duration::from_millis(20);
/// How long the program may take to say goodbye before it is killed.
const STOP_WITHIN: Duration = Duration::from_millis(1_500);

/// Replaces itself with the program in `$@` after starting the watcher. The
/// watcher ignores the polite signal, so it is still there to send the last
/// one. Fixed text: the program and its arguments arrive as parameters.
const LAUNCHER: &str = r#"exec 3<&0
(trap '' TERM INT HUP; read -r _ <&3; kill -TERM 0; sleep 2; kill -KILL 0) >/dev/null 2>&1 &
exec "$@" </dev/null 3<&-"#;

/// Why there is no tunnel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TunnelError {
    NotStarted,
    /// The program ended before it had a connection.
    Ended,
    TimedOut,
    Cancelled,
}

impl TunnelError {
    pub fn message(self) -> &'static str {
        match self {
            Self::NotStarted => "cloudflared could not be started.",
            Self::Ended => {
                "cloudflared ended before it connected. Check the internet connection and try again."
            }
            Self::TimedOut => {
                "cloudflared did not connect in time. A firewall or a filter may block it."
            }
            Self::Cancelled => "Sharing was stopped before it started.",
        }
    }
}

enum Fact {
    Host(String),
    Connected,
}

/// A running tunnel. Dropping it ends the program.
#[derive(Debug)]
pub struct Tunnel {
    child: Child,
    /// Closing this pipe is what the watcher waits for.
    _lifeline: Option<ChildStdin>,
    host: String,
    ended: watch::Receiver<bool>,
    stopped: bool,
}

impl Tunnel {
    /// Starts `program` for `origin` and waits until it is connected. Blocks
    /// for at most `within`; run it off the async threads.
    pub fn open(
        program: &Path,
        origin: SocketAddr,
        within: Duration,
        is_cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, TunnelError> {
        if is_cancelled() {
            return Err(TunnelError::Cancelled);
        }
        let mut child = Command::new("/bin/sh")
            .args(["-c", LAUNCHER, "neati-share"])
            .arg(program)
            .args(["tunnel", "--config", "/dev/null", "--no-autoupdate"])
            .args(["--metrics", "127.0.0.1:0", "--grace-period", "500ms"])
            .args(["--url", &format!("http://{origin}")])
            .env_clear()
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .env("HOME", "/var/empty")
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .map_err(|_| TunnelError::NotStarted)?;
        let lifeline = child.stdin.take();
        let output = child.stderr.take();
        let (facts, learned) = mpsc::channel();
        let (end, ended) = watch::channel(false);
        // From here on every way out drops the tunnel, which ends the child.
        let mut tunnel = Self {
            child,
            _lifeline: lifeline,
            host: String::new(),
            ended,
            stopped: false,
        };
        let Some(output) = output else {
            return Err(TunnelError::NotStarted);
        };
        std::thread::spawn(move || {
            read_facts(output, &facts);
            drop(facts);
            end.send_replace(true);
        });

        let deadline = Instant::now() + within;
        let mut connected = false;
        while !connected || tunnel.host.is_empty() {
            if is_cancelled() {
                return Err(TunnelError::Cancelled);
            }
            if Instant::now() >= deadline {
                return Err(TunnelError::TimedOut);
            }
            match learned.recv_timeout(POLL) {
                Ok(Fact::Host(host)) => tunnel.host = host,
                Ok(Fact::Connected) => connected = true,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(TunnelError::Ended),
            }
        }
        Ok(tunnel)
    }

    /// The public address, without a path.
    pub fn url(&self) -> String {
        format!("https://{}", self.host)
    }

    /// Resolves when the program is gone, whoever ended it.
    pub fn ended(&self) -> impl std::future::Future<Output = ()> + Send + 'static {
        let mut ended = self.ended.clone();
        async move {
            let _ = ended.wait_for(|ended| *ended).await;
        }
    }

    /// Ends the program and its group, politely first. Returns once it is
    /// gone. Safe to call twice.
    pub fn stop(&mut self) {
        if std::mem::replace(&mut self.stopped, true) {
            return;
        }
        let group = self.child.id() as libc::pid_t;
        signal(group, libc::SIGTERM);
        let deadline = Instant::now() + STOP_WITHIN;
        while Instant::now() < deadline && matches!(self.child.try_wait(), Ok(None)) {
            std::thread::sleep(POLL);
        }
        // The watcher ignores the first signal, so the group still exists and
        // its number cannot belong to anyone else.
        signal(group, libc::SIGKILL);
        let _ = self.child.wait();
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.stop();
    }
}

fn signal(group: libc::pid_t, signal: libc::c_int) {
    if group > 1 {
        // SAFETY: a plain signal to the process group this module created.
        unsafe {
            libc::kill(-group, signal);
        }
    }
}

/// Reads until the program closes its output, so it never blocks on a full
/// pipe, and keeps at most one line.
fn read_facts(mut output: impl Read, facts: &mpsc::Sender<Fact>) {
    let mut line = Vec::new();
    let mut piece = [0; 4096];
    loop {
        let read = match output.read(&mut piece) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        for byte in &piece[..read] {
            if *byte != b'\n' {
                if line.len() < MAX_LINE_BYTES {
                    line.push(*byte);
                }
                continue;
            }
            let text = String::from_utf8_lossy(&line);
            // Nobody listens any more once the tunnel is up.
            if let Some(host) = public_host(&text) {
                let _ = facts.send(Fact::Host(host));
            } else if text.contains(CONNECTED) {
                let _ = facts.send(Fact::Connected);
            }
            line.clear();
        }
    }
}

/// The host name in the program's banner, and only that: an exact
/// `https://<label>.trycloudflare.com` that is not Cloudflare's own service
/// address and has no path behind it.
fn public_host(line: &str) -> Option<String> {
    let (_, rest) = line.split_once("https://")?;
    let label: String = rest
        .chars()
        .take_while(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || *character == '-'
        })
        .collect();
    let after = rest[label.len()..].strip_prefix(DOMAIN)?;
    let closed = after
        .chars()
        .next()
        .is_none_or(|character| character.is_whitespace() || character == '|');
    (closed && !label.is_empty() && label.len() <= 63 && label != "api")
        .then(|| format!("{label}{DOMAIN}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    const BANNER: &str = r#"
echo '2026-12-28T00:00:00Z INF Requesting new quick Tunnel on trycloudflare.com...' >&2
echo '2026-12-28T00:00:01Z INF |  https://quiet-river-demo.trycloudflare.com                  |' >&2
echo '2026-12-28T00:00:02Z INF Registered tunnel connection connIndex=0' >&2
"#;

    /// A stand-in for `cloudflared`. No test opens a real tunnel.
    fn fake(folder: &Path, body: &str) -> PathBuf {
        let path = folder.join("cloudflared");
        std::fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn origin() -> SocketAddr {
        "127.0.0.1:4555".parse().unwrap()
    }

    fn open(program: &Path) -> Result<Tunnel, TunnelError> {
        Tunnel::open(program, origin(), Duration::from_secs(20), &|| false)
    }

    fn group_exists(group: libc::pid_t) -> bool {
        unsafe { libc::kill(-group, 0) == 0 }
    }

    fn wait_until_gone(group: libc::pid_t) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while group_exists(group) {
            assert!(Instant::now() < deadline, "the group is still running");
            std::thread::sleep(POLL);
        }
    }

    #[test]
    fn it_reports_the_public_address_and_runs_nothing_but_a_quick_tunnel() {
        let folder = tempfile::tempdir().unwrap();
        let seen = folder.path().join("seen");
        let program = fake(
            folder.path(),
            &format!(
                "{{ echo \"$@\"; env; }} > '{}'\n{BANNER}\nexec sleep 60",
                seen.display()
            ),
        );
        let tunnel = open(&program).unwrap();
        assert_eq!(tunnel.url(), "https://quiet-river-demo.trycloudflare.com");
        let seen = std::fs::read_to_string(seen).unwrap();
        let mut lines = seen.lines();
        assert_eq!(
            lines.next(),
            Some("tunnel --config /dev/null --no-autoupdate --metrics 127.0.0.1:0 --grace-period 500ms --url http://127.0.0.1:4555")
        );
        let mut names: Vec<&str> = lines.filter_map(|line| line.split('=').next()).collect();
        // The shell itself adds the last three.
        names.retain(|name| !matches!(*name, "PWD" | "SHLVL" | "_"));
        names.sort_unstable();
        assert_eq!(names, ["HOME", "PATH"]);
        assert!(seen.contains("HOME=/var/empty"));
    }

    #[test]
    fn stopping_ends_the_whole_group_even_when_the_program_refuses() {
        let folder = tempfile::tempdir().unwrap();
        let program = fake(
            folder.path(),
            &format!("trap '' TERM\n{BANNER}\nsleep 60 &\nwhile :; do sleep 1; done"),
        );
        let mut tunnel = open(&program).unwrap();
        let group = tunnel.child.id() as libc::pid_t;
        assert!(group_exists(group));
        let started = Instant::now();
        tunnel.stop();
        assert!(started.elapsed() < Duration::from_secs(5));
        wait_until_gone(group);
        tunnel.stop();
    }

    #[test]
    fn the_program_ends_when_neati_disappears() {
        let folder = tempfile::tempdir().unwrap();
        let program = fake(folder.path(), &format!("{BANNER}\nexec sleep 60"));
        let mut tunnel = open(&program).unwrap();
        let group = tunnel.child.id() as libc::pid_t;
        // What the system does with neati's end of the pipe after a crash.
        tunnel._lifeline = None;
        tunnel.child.wait().unwrap();
        wait_until_gone(group);
        tunnel.stopped = true;
    }

    #[tokio::test]
    async fn a_program_that_ends_by_itself_is_noticed() {
        let folder = tempfile::tempdir().unwrap();
        let program = fake(folder.path(), &format!("{BANNER}\nsleep 1"));
        let tunnel = open(&program).unwrap();
        tokio::time::timeout(Duration::from_secs(20), tunnel.ended())
            .await
            .expect("the end is reported");
    }

    #[test]
    fn a_program_that_never_connects_is_ended() {
        let folder = tempfile::tempdir().unwrap();
        let failing = fake(
            folder.path(),
            "echo 'failed to request quick Tunnel' >&2\nexit 1",
        );
        assert_eq!(open(&failing).unwrap_err(), TunnelError::Ended);
        assert_eq!(
            open(&folder.path().join("absent")).unwrap_err(),
            TunnelError::Ended
        );

        let silent = fake(folder.path(), "exec sleep 60");
        let started = Instant::now();
        assert_eq!(
            Tunnel::open(&silent, origin(), Duration::from_millis(200), &|| false).unwrap_err(),
            TunnelError::TimedOut
        );
        let asked = std::cell::Cell::new(0);
        assert_eq!(
            Tunnel::open(&silent, origin(), Duration::from_secs(60), &|| {
                asked.set(asked.get() + 1);
                asked.get() > 3
            })
            .unwrap_err(),
            TunnelError::Cancelled
        );
        assert!(started.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn a_flood_of_output_neither_blocks_the_program_nor_piles_up() {
        let folder = tempfile::tempdir().unwrap();
        let program = fake(
            folder.path(),
            &format!(
                "head -c 3000000 /dev/zero | tr '\\0' x >&2\necho >&2\n{BANNER}\nexec sleep 60"
            ),
        );
        assert!(open(&program).is_ok());
    }

    #[test]
    fn only_the_banner_address_is_taken_as_the_public_host() {
        assert_eq!(
            public_host("INF |  https://a-b-c.trycloudflare.com   |").as_deref(),
            Some("a-b-c.trycloudflare.com")
        );
        for line in [
            "Post \"https://api.trycloudflare.com/tunnel\": timeout",
            "https://api.trycloudflare.com",
            "https://developers.cloudflare.com/x",
            "https://evil.example/.trycloudflare.com",
            "https://a.trycloudflare.com.evil.example",
            "https://a.trycloudflare.com/path",
            "https://.trycloudflare.com",
            "http://a.trycloudflare.com",
        ] {
            assert_eq!(public_host(line), None, "{line}");
        }
    }
}
