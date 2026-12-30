//! The Homebrew on this Mac: which casks it installed, and upgrading one.

use neati_core::domain::app_updates::cask::is_plain_token;
use neati_platform::PlatformEnvironment;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

/// A large app over a slow connection.
const UPGRADE_TIMEOUT: Duration = Duration::from_secs(30 * 60);

pub trait Homebrew: Send + Sync {
    fn installed_casks(&self) -> HashSet<String>;
    /// Upgrades one cask. The caller reads the app afterwards; this only says
    /// why Homebrew stopped, when it did.
    fn upgrade(&self, token: &str) -> Result<(), String>;
}

pub struct NativeHomebrew {
    environment: Arc<PlatformEnvironment>,
}

impl NativeHomebrew {
    pub fn new(environment: Arc<PlatformEnvironment>) -> Self {
        Self { environment }
    }

    fn executable(&self) -> Option<PathBuf> {
        executable(&self.environment)
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn executable(environment: &PlatformEnvironment) -> Option<PathBuf> {
    let found = crate::tooling::resolve_with("brew", environment)?;
    crate::cleaner::trusted_brew(&found).ok()
}

/// neati works with Homebrew only on macOS.
#[cfg(not(target_os = "macos"))]
pub(crate) fn executable(_environment: &PlatformEnvironment) -> Option<PathBuf> {
    None
}

/// Where this Homebrew keeps what it installed.
pub(crate) fn prefix(brew: &Path) -> &'static Path {
    Path::new(if brew.starts_with("/opt/homebrew") {
        "/opt/homebrew"
    } else {
        "/usr/local"
    })
}

/// Homebrew with nobody at a terminal: no colours, hints, questions or
/// passwords.
pub(crate) fn quiet_command(brew: &Path) -> Command {
    let mut command = Command::new(brew);
    for (name, value) in [
        ("HOMEBREW_NO_COLOR", "1"),
        ("HOMEBREW_NO_ENV_HINTS", "1"),
        ("HOMEBREW_NO_ASK", "1"),
        ("NO_COLOR", "1"),
        ("SUDO_ASKPASS", "/usr/bin/false"),
    ] {
        command.env(name, value);
    }
    command.stdin(std::process::Stdio::null());
    command
}

impl Homebrew for NativeHomebrew {
    fn installed_casks(&self) -> HashSet<String> {
        // `/opt/homebrew/bin/brew` and `/usr/local/Homebrew/bin/brew`.
        let Some(brew) = self.executable() else {
            return HashSet::new();
        };
        std::fs::read_dir(prefix(&brew).join("Caskroom"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect()
    }

    fn upgrade(&self, token: &str) -> Result<(), String> {
        if !is_plain_token(token) {
            return Err("Homebrew has no such app.".to_string());
        }
        let brew = self
            .executable()
            .ok_or("Homebrew was not found on this Mac.")?;
        let mut command = quiet_command(&brew);
        command
            .args(["upgrade", "--cask", "--greedy", token])
            // Only this app changes: no clean-up of others, and an app that
            // was opened meanwhile is not closed.
            .env("HOMEBREW_NO_INSTALL_CLEANUP", "1")
            .env("HOMEBREW_NO_UPGRADE_QUIT_CASKS", "1");
        let output = neati_platform::subprocess::run_with_timeout(command, UPGRADE_TIMEOUT)
            .map_err(|_| "Homebrew did not finish. Try again later.".to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(explain(
                &format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&output.stderr),
                    String::from_utf8_lossy(&output.stdout)
                ),
                token,
            ))
        }
    }
}

/// Homebrew's own reason in words that say what to do next.
fn explain(text: &str, token: &str) -> String {
    let says = |needle: &str| text.contains(needle);
    if says("App Management") || says("Operation not permitted") {
        return "macOS did not let neati replace the app. Allow neati in System Settings → \
                Privacy & Security → App Management, then try again."
            .to_string();
    }
    if says("sudo:") || says("a terminal is required") || says("password is required") {
        return format!(
            "This one needs an administrator. In Terminal, run: brew upgrade --cask {token}"
        );
    }
    stopped(text)
}

/// Homebrew's own first error, short and without paths.
pub(crate) fn stopped(text: &str) -> String {
    let reason = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("Error: "))
        .map(crate::diagnostics::sanitize_log)
        .map(|reason| reason.chars().take(200).collect::<String>());
    match reason {
        Some(reason) => format!("Homebrew stopped: {reason}"),
        None => "Homebrew stopped without saying why.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reason(said: &str) -> String {
        explain(said, "tool")
    }

    #[test]
    fn a_failure_says_what_to_do_next() {
        assert!(reason("Error: Operation not permitted @ apply2files").contains("App Management"));
        assert!(reason("sudo: a terminal is required to read the password")
            .contains("brew upgrade --cask tool"));
        assert_eq!(
            reason("==> Upgrading\nError: SHA-256 mismatch\nExpected: x"),
            "Homebrew stopped: SHA-256 mismatch"
        );
        assert_eq!(reason(""), "Homebrew stopped without saying why.");
    }

    #[test]
    fn a_token_that_is_an_option_never_reaches_homebrew() {
        let environment = PlatformEnvironment::simulated(neati_platform::PathFlavor::Posix);
        let homebrew = NativeHomebrew::new(Arc::new(environment));
        assert_eq!(
            homebrew.upgrade("--force").unwrap_err(),
            "Homebrew has no such app."
        );
    }
}
