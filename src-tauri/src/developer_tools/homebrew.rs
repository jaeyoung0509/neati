//! Homebrew's command-line tools: which have a newer version, and which
//! nothing needs any more.

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::Arc;
use std::time::Duration;

use neati_core::domain::app_updates::cask::is_plain_token;
use neati_platform::subprocess::{run_for_whole_output, run_with_timeout};
use neati_platform::{PlatformEnvironment, SubprocessError};
use serde::Deserialize;

use crate::app_updates::homebrew::{executable, prefix, quiet_command, stopped};

const ASK_TIMEOUT: Duration = Duration::from_secs(2 * 60);
const REFRESH_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// A tool that is built here instead of downloaded.
const UPGRADE_TIMEOUT: Duration = Duration::from_secs(60 * 60);
const NOT_FOUND: &str = "Homebrew was not found on this Mac.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outdated {
    pub name: String,
    pub installed: String,
    pub newer: String,
    pub pinned: bool,
}

pub trait Formulae: Send + Sync {
    fn is_there(&self) -> bool;
    /// Fetches Homebrew's current list of versions. Uses the network.
    fn refresh(&self) -> bool;
    fn outdated(&self) -> Result<Vec<Outdated>, String>;
    /// The version in use now.
    fn version(&self, name: &str) -> Option<String>;
    fn asked_for(&self, name: &str) -> bool;
    fn bytes(&self, name: &str) -> u64;
    fn unneeded(&self) -> Result<Vec<String>, String>;
    fn upgrade(&self, name: &str) -> Result<(), String>;
    /// Uninstalls what [`Self::unneeded`] names at that moment.
    fn remove_unneeded(&self) -> Result<(), String>;
}

pub struct NativeFormulae {
    environment: Arc<PlatformEnvironment>,
}

impl NativeFormulae {
    pub fn new(environment: Arc<PlatformEnvironment>) -> Self {
        Self { environment }
    }

    /// A question. Its answer decides what changes, so all of it must be here.
    fn ask(&self, arguments: &[&str]) -> Result<String, String> {
        self.run(arguments, |command| {
            run_for_whole_output(command, ASK_TIMEOUT)
        })
    }

    fn change(&self, arguments: &[&str], timeout: Duration) -> Result<(), String> {
        self.run(arguments, |command| run_with_timeout(command, timeout))
            .map(drop)
    }

    fn run(
        &self,
        arguments: &[&str],
        start: impl FnOnce(Command) -> Result<Output, SubprocessError>,
    ) -> Result<String, String> {
        let brew = executable(&self.environment).ok_or(NOT_FOUND)?;
        let mut command = quiet_command(&brew);
        command
            .args(arguments)
            // The versions the person was shown stay the versions asked about.
            .env("HOMEBREW_NO_AUTO_UPDATE", "1")
            // Replacing a tool removes its old version and nothing else.
            .env("HOMEBREW_NO_AUTOREMOVE", "1")
            .env("HOMEBREW_CLEANUP_PERIODIC_FULL_DAYS", "36500");
        let output =
            start(command).map_err(|_| "Homebrew did not finish. Try again later.".to_string())?;
        let said = String::from_utf8_lossy(&output.stdout).into_owned();
        if output.status.success() {
            Ok(said)
        } else {
            Err(stopped(&format!(
                "{}\n{said}",
                String::from_utf8_lossy(&output.stderr)
            )))
        }
    }

    fn cellar(&self, name: &str) -> Option<PathBuf> {
        let brew = executable(&self.environment)?;
        is_formula(name).then(|| prefix(&brew).join("Cellar").join(short(name)))
    }
}

impl Formulae for NativeFormulae {
    fn is_there(&self) -> bool {
        executable(&self.environment).is_some()
    }

    fn refresh(&self) -> bool {
        self.change(&["update"], REFRESH_TIMEOUT).is_ok()
    }

    fn outdated(&self) -> Result<Vec<Outdated>, String> {
        parse_outdated(&self.ask(&["outdated", "--formula", "--json=v2"])?)
            .ok_or_else(|| "Homebrew answered in a way neati does not know.".to_string())
    }

    fn version(&self, name: &str) -> Option<String> {
        let brew = executable(&self.environment)?;
        if !is_formula(name) {
            return None;
        }
        // `opt/<name>` points at the version in use.
        let link = std::fs::read_link(prefix(&brew).join("opt").join(short(name))).ok()?;
        Some(link.file_name()?.to_string_lossy().into_owned())
    }

    fn asked_for(&self, name: &str) -> bool {
        #[derive(Deserialize)]
        struct Receipt {
            #[serde(default)]
            installed_on_request: bool,
        }
        let Some((cellar, version)) = self.cellar(name).zip(self.version(name)) else {
            return false;
        };
        std::fs::read(cellar.join(version).join("INSTALL_RECEIPT.json"))
            .ok()
            .and_then(|receipt| serde_json::from_slice::<Receipt>(&receipt).ok())
            .is_some_and(|receipt| receipt.installed_on_request)
    }

    fn bytes(&self, name: &str) -> u64 {
        self.cellar(name)
            .map_or(0, |folder| super::allocated(&folder))
    }

    fn unneeded(&self) -> Result<Vec<String>, String> {
        parse_unneeded(&self.ask(&["autoremove", "--dry-run"])?)
            .ok_or_else(|| "Homebrew answered in a way neati does not know.".to_string())
    }

    fn upgrade(&self, name: &str) -> Result<(), String> {
        if !is_formula(name) {
            return Err("Homebrew has no such tool.".to_string());
        }
        self.change(&["upgrade", "--formula", name], UPGRADE_TIMEOUT)
    }

    fn remove_unneeded(&self) -> Result<(), String> {
        self.change(&["autoremove"], ASK_TIMEOUT)
    }
}

/// `git`, or `owner/tap/tool`.
fn is_formula(name: &str) -> bool {
    let parts: Vec<&str> = name.split('/').collect();
    matches!(parts.len(), 1 | 3)
        && parts
            .iter()
            .all(|part| is_plain_token(part) && !part.starts_with('.'))
}

fn short(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

fn parse_outdated(json: &str) -> Option<Vec<Outdated>> {
    #[derive(Deserialize)]
    struct Answer {
        formulae: Vec<Formula>,
    }
    #[derive(Deserialize)]
    struct Formula {
        name: String,
        installed_versions: Vec<String>,
        current_version: String,
        #[serde(default)]
        pinned: bool,
    }
    Some(
        serde_json::from_str::<Answer>(json)
            .ok()?
            .formulae
            .into_iter()
            .filter(|formula| is_formula(&formula.name))
            .filter_map(|formula| {
                Some(Outdated {
                    installed: formula.installed_versions.last()?.clone(),
                    name: formula.name,
                    newer: formula.current_version,
                    pinned: formula.pinned,
                })
            })
            .collect(),
    )
}

/// "==> Would autoremove 2 unneeded formulae:" and a name on each line, or
/// nothing at all.
fn parse_unneeded(said: &str) -> Option<Vec<String>> {
    let mut lines = said.lines().map(str::trim).filter(|line| !line.is_empty());
    let Some(first) = lines.next() else {
        return Some(Vec::new());
    };
    let count: usize = first
        .strip_prefix("==> Would autoremove ")?
        .split(' ')
        .next()?
        .parse()
        .ok()?;
    let names: Vec<String> = lines.map(str::to_string).collect();
    (names.len() == count && names.iter().all(|name| is_formula(name))).then_some(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_is_read_with_pins_and_taps() {
        let read = parse_outdated(
            r#"{"formulae":[
              {"name":"git","installed_versions":["2.40.0","2.41.0"],"current_version":"2.52.0","pinned":false,"pinned_version":null},
              {"name":"can1357/tap/omp","installed_versions":["1"],"current_version":"2_1","pinned":true,"pinned_version":"1"},
              {"name":"--force","installed_versions":["1"],"current_version":"2","pinned":false}
            ],"casks":[]}"#,
        )
        .unwrap();
        assert_eq!(read.len(), 2);
        assert_eq!(
            (read[0].installed.as_str(), read[0].newer.as_str()),
            ("2.41.0", "2.52.0")
        );
        assert!(read[1].pinned);
        assert_eq!(short(&read[1].name), "omp");
        assert!(parse_outdated("Error: no").is_none());
    }

    #[test]
    fn unneeded_tools_are_read_only_when_every_line_is_understood() {
        assert_eq!(parse_unneeded("\n"), Some(vec![]));
        assert_eq!(
            parse_unneeded("==> Would autoremove 2 unneeded formulae:\nabseil\npython@3.9\n"),
            Some(vec!["abseil".to_string(), "python@3.9".to_string()])
        );
        assert_eq!(
            parse_unneeded("==> Would autoremove 2 unneeded formulae:\nabseil"),
            None
        );
        assert_eq!(parse_unneeded("Warning: something else"), None);
    }

    #[test]
    fn a_name_that_is_an_option_or_a_path_never_reaches_homebrew() {
        for name in ["--force", "", "..", "a/b", "../../x", "a/../b", "a b"] {
            assert!(!is_formula(name), "{name}");
        }
        for name in ["git", "gtk+", "python@3.12", "can1357/tap/omp"] {
            assert!(is_formula(name), "{name}");
        }
    }
}
