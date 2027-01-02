//! Asking launchd what it holds, and turning one of the person's items off or
//! on. Every argument is fixed except a label that passed `is_usable_label`
//! and the path of a file the inventory read.

use neati_core::domain::startup::{is_usable_label, LaunchdFacts};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

const LAUNCHCTL: &str = "/bin/launchctl";
const TIMEOUT: Duration = Duration::from_secs(10);

/// One domain as launchd describes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Domain {
    /// Label to whether a process runs for it.
    services: HashMap<String, bool>,
    disabled: HashSet<String>,
}

impl Domain {
    /// A domain a test states: what is loaded, and what of it is off.
    #[cfg(test)]
    pub fn stating(loaded: &[&str], off: &[String]) -> Self {
        Self {
            services: loaded
                .iter()
                .filter(|label| !off.iter().any(|off| off == *label))
                .map(|label| (label.to_string(), false))
                .collect(),
            disabled: off.iter().cloned().collect(),
        }
    }

    pub fn facts(&self, label: &str) -> LaunchdFacts {
        let running = self.services.get(label).copied();
        LaunchdFacts {
            loaded: running.is_some(),
            running: running == Some(true),
            disabled: self.disabled.contains(label),
        }
    }
}

/// `None` for a domain launchd did not describe.
#[derive(Debug, Clone, Default)]
pub struct Launchd {
    pub person: Option<Domain>,
    pub computer: Option<Domain>,
}

pub trait LaunchControl: Send + Sync {
    fn observe(&self) -> Launchd;
    /// Keeps it from starting again and stops it now.
    fn turn_off(&self, label: &str) -> Result<(), String>;
    /// Lets it start again, and starts it now where macOS allows that.
    fn turn_on(&self, label: &str, definition: &Path) -> Result<(), String>;
    /// Makes launchd forget a loaded item. One it does not hold is fine.
    fn forget(&self, label: &str);
}

pub struct NativeLaunchControl {
    user_id: Option<u32>,
}

impl NativeLaunchControl {
    pub fn new(user_id: Option<u32>) -> Self {
        Self { user_id }
    }

    fn domain(&self) -> Result<String, String> {
        self.user_id
            .filter(|_| cfg!(target_os = "macos"))
            .map(|id| format!("gui/{id}"))
            .ok_or_else(|| "neati could not tell who is logged in.".to_string())
    }

    fn target(&self, label: &str) -> Result<String, String> {
        if !is_usable_label(label) {
            return Err("macOS does not accept this item's name.".to_string());
        }
        Ok(format!("{}/{label}", self.domain()?))
    }

    fn run(arguments: &[&std::ffi::OsStr]) -> Option<std::process::Output> {
        let mut command = Command::new(LAUNCHCTL);
        command.args(arguments);
        neati_platform::subprocess::run_with_timeout(command, TIMEOUT).ok()
    }

    /// Nothing when any of the answer is missing: an item that was cut off
    /// would read as one launchd does not know.
    fn describe(domain: &str) -> Option<Domain> {
        let mut command = Command::new(LAUNCHCTL);
        command.args(["print", domain]);
        let output = neati_platform::subprocess::run_for_whole_output(command, TIMEOUT).ok()?;
        output
            .status
            .success()
            .then(|| parse_domain(&String::from_utf8_lossy(&output.stdout)))
    }
}

impl LaunchControl for NativeLaunchControl {
    fn observe(&self) -> Launchd {
        let Ok(domain) = self.domain() else {
            return Launchd::default();
        };
        Launchd {
            person: Self::describe(&domain),
            computer: Self::describe("system"),
        }
    }

    fn turn_off(&self, label: &str) -> Result<(), String> {
        let target = self.target(label)?;
        let disabled = Self::run(&["disable".as_ref(), target.as_ref()])
            .is_some_and(|output| output.status.success());
        if !disabled {
            return Err("macOS did not let neati turn this off.".to_string());
        }
        self.forget(label);
        Ok(())
    }

    fn turn_on(&self, label: &str, definition: &Path) -> Result<(), String> {
        let target = self.target(label)?;
        let enabled = Self::run(&["enable".as_ref(), target.as_ref()])
            .is_some_and(|output| output.status.success());
        if !enabled {
            return Err("macOS did not let neati turn this on.".to_string());
        }
        // Refused when it is loaded already or switched off in System Settings.
        // The caller reads launchd again and says which state it ended in.
        let _ = Self::run(&[
            "bootstrap".as_ref(),
            self.domain()?.as_ref(),
            definition.as_os_str(),
        ]);
        Ok(())
    }

    fn forget(&self, label: &str) {
        if let Ok(target) = self.target(label) {
            let _ = Self::run(&["bootout".as_ref(), target.as_ref()]);
        }
    }
}

/// Reads the two blocks of `launchctl print <domain>` that matter:
///
/// ```text
///     services = {
///             1609      -     com.wizvera.delfino
///     }
///     disabled services = {
///             "com.x" => disabled
///     }
/// ```
fn parse_domain(text: &str) -> Domain {
    enum Block {
        None,
        Services,
        Disabled,
    }
    let mut block = Block::None;
    let mut domain = Domain::default();
    for line in text.lines() {
        let line = line.trim();
        match line {
            "services = {" => block = Block::Services,
            "disabled services = {" => block = Block::Disabled,
            "}" => block = Block::None,
            _ => match block {
                Block::None => {}
                Block::Services => {
                    let mut fields = line.splitn(3, '\t').map(str::trim);
                    let (first, rest) = (fields.next().unwrap_or(""), fields.last().unwrap_or(""));
                    let pid = first.split_whitespace().next().unwrap_or("0");
                    if !rest.is_empty() {
                        domain
                            .services
                            .insert(rest.to_string(), pid.parse::<u32>().is_ok_and(|id| id > 0));
                    }
                }
                Block::Disabled => {
                    if let Some((label, "disabled" | "true")) = line.split_once(" => ") {
                        domain.disabled.insert(label.trim_matches('"').to_string());
                    }
                }
            },
        }
    }
    domain
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shape of `launchctl print gui/501` on macOS 27.0.
    const PRINTED: &str = "gui/501 = {\n\ttype = gui\n\tservices = {\n\t\t       0      0 \tcom.google.GoogleUpdater.wake\n\t\t    1609      - \tcom.wizvera.delfino\n\t\t       0     78 \tMy Agent\n\t}\n\tunmanaged processes = {\n\t\tcom.apple.xpc.launchd.unmanaged.x.1 = {\n\t\t\tactive count = 3\n\t\t}\n\t}\n\tdisabled services = {\n\t\t\"com.docker.helper\" => enabled\n\t\t\"com.old.agent\" => disabled\n\t}\n}\n";

    #[test]
    fn a_domain_says_what_is_loaded_running_and_off() {
        let domain = parse_domain(PRINTED);
        let facts = |label| {
            let facts = domain.facts(label);
            (facts.loaded, facts.running, facts.disabled)
        };
        assert_eq!(facts("com.wizvera.delfino"), (true, true, false));
        assert_eq!(facts("com.google.GoogleUpdater.wake"), (true, false, false));
        assert_eq!(facts("My Agent"), (true, false, false));
        assert_eq!(facts("com.old.agent"), (false, false, true));
        assert_eq!(facts("com.docker.helper"), (false, false, false));
        assert_eq!(domain.services.len(), 3);
    }

    #[test]
    fn a_label_that_could_name_another_target_never_reaches_launchctl() {
        let control = NativeLaunchControl::new(Some(501));
        assert!(control.target("com.x/../../system/y").is_err());
        assert!(NativeLaunchControl::new(None).target("com.x").is_err());
    }
}
