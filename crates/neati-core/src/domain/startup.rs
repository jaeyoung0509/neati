//! What starts by itself on this Mac, and what a person may do about it (#611).
//!
//! The rules here take facts and answer questions: what an item is called,
//! whether it is on, and which one action fits it. Reading property lists,
//! launchd and signatures belongs to the desktop crate.

use serde::{Deserialize, Serialize};
use std::path::{Component, Path};

/// Where an item is registered, which decides who may change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum StartupScope {
    /// The person's own `~/Library/LaunchAgents`.
    Person,
    /// `/Library/LaunchAgents`: runs as whoever logs in.
    Shared,
    /// `/Library/LaunchDaemons`: runs for the whole Mac, logged in or not.
    Computer,
    /// A helper inside an installed app, registered by that app.
    App,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum StartupState {
    Running,
    /// macOS holds it and starts it when its time comes.
    Ready,
    /// Turned off by the person, here or with launchd.
    Off,
    /// Registered but not held by macOS: usually switched off in System
    /// Settings, which no app can read.
    NotLoaded,
    /// launchd did not answer.
    Unknown,
}

/// When macOS starts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum StartupTrigger {
    Login,
    Schedule,
    WhenNeeded,
}

/// Whether the program an item starts is still there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum StartupProgram {
    Present,
    /// Certainly gone from a disk that is certainly connected.
    Missing,
    /// Not named, not readable, or on a disk that may be disconnected.
    Unknown,
}

/// The one action that fits an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum StartupControl {
    /// neati can turn it off and on.
    Switch,
    /// A leftover the person may remove.
    Remove,
    /// Only an administrator may change it, in System Settings.
    SystemSettings,
    /// neati's own item, which has its own setting.
    NeatiSettings,
    None,
}

/// What launchd says about one label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaunchdFacts {
    pub loaded: bool,
    pub running: bool,
    pub disabled: bool,
}

pub fn state_of(facts: Option<LaunchdFacts>) -> StartupState {
    match facts {
        None => StartupState::Unknown,
        Some(facts) if facts.running => StartupState::Running,
        Some(facts) if facts.disabled => StartupState::Off,
        Some(facts) if facts.loaded => StartupState::Ready,
        Some(_) => StartupState::NotLoaded,
    }
}

/// `label_usable` is [`is_usable_label`] of the item's label.
pub fn control_of(
    scope: StartupScope,
    program: StartupProgram,
    label_usable: bool,
    is_neati: bool,
) -> StartupControl {
    if is_neati {
        return StartupControl::NeatiSettings;
    }
    match (scope, program) {
        (StartupScope::Person, StartupProgram::Missing) => StartupControl::Remove,
        (StartupScope::Person | StartupScope::Shared, _) if label_usable => StartupControl::Switch,
        (StartupScope::Person, _) => StartupControl::None,
        _ => StartupControl::SystemSettings,
    }
}

/// A label that can be named to launchd without meaning anything else there.
pub fn is_usable_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 255
        && !label.starts_with(['-', '.'])
        && label
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "._-+@ ".contains(character))
}

/// Whether an item is macOS's own. Anyone may write an Apple label, so the
/// program has to be in a place only macOS updates write to as well, and a
/// general tool there, such as a shell, runs whatever its arguments say.
pub fn is_apple_item(label: &str, program: Option<&str>) -> bool {
    label.starts_with("com.apple.")
        && program.is_some_and(|program| {
            let path = Path::new(program);
            let plain = path
                .components()
                .all(|part| matches!(part, Component::RootDir | Component::Normal(_)));
            plain
                && ["/System", "/usr/libexec", "/Library/Apple"]
                    .iter()
                    .any(|root| path.starts_with(root))
        })
}

/// A disk other than the startup disk may simply be unplugged.
pub fn is_on_removable_place(path: &Path) -> bool {
    path.starts_with("/Volumes") || path.starts_with("/Network")
}

/// The part of a command that says whose it is: the first absolute path that
/// is not one of the system's own tools, so `/bin/sh /Library/Foo/start` is
/// Foo's and not the shell's.
pub fn telling_path<'a>(command: impl IntoIterator<Item = &'a str>) -> Option<&'a Path> {
    let mut first = None;
    let mut parts = command.into_iter();
    while let Some(part) = parts.next() {
        // What follows is a script's text, then arguments that name anything
        // its writer likes. Only a text that is one path says what runs.
        if first.is_some() && part.starts_with('-') && !part.starts_with("--") && part.contains('c')
        {
            return parts
                .next()
                .filter(|text| {
                    text.chars()
                        .all(|c| c.is_alphanumeric() || "/._-".contains(c))
                })
                .map(Path::new)
                .filter(|path| path.is_absolute())
                .or(first);
        }
        let path = Path::new(part);
        if !path.is_absolute() {
            continue;
        }
        first = first.or(Some(path));
        let system = ["/bin", "/sbin", "/usr/bin", "/usr/sbin", "/usr/libexec"];
        if !system.iter().any(|root| path.starts_with(root)) {
            return Some(path);
        }
    }
    first
}

/// What to call an item nobody named: the folder its maker chose for it, then
/// the app bundle, then the file. A person knows "TouchEn nxKey", not
/// `TEK_Daemon`.
pub fn name_from_path(path: &Path) -> Option<String> {
    let parts: Vec<&str> = path
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    let (file, folders) = parts.split_last()?;
    let app = parts
        .iter()
        .position(|part| part.ends_with(".app"))
        .map(|at| (at, parts[at].trim_end_matches(".app")));
    let folders = &folders[..app.map_or(folders.len(), |(at, _)| at.min(folders.len()))];
    let start = folders
        .iter()
        .position(|part| *part == "Application Support" || *part == "Applications");
    if let Some(start) = start {
        match &folders[start + 1..] {
            [] => {}
            [only] => return Some((*only).to_string()),
            // "Steam/SteamApps" is Steam; "raonsecure/TouchEn nxKey" is not
            // raonsecure.
            [maker, product, ..] => {
                let own_folder = product.to_lowercase().starts_with(&maker.to_lowercase());
                return Some((if own_folder { maker } else { product }).to_string());
            }
        }
    }
    Some(app.map_or(*file, |(_, name)| name).to_string())
}

/// The maker's word in a reverse-DNS label: `com.docker.vmnetd` is "Docker".
/// Anything else is shown as it is.
pub fn name_from_label(label: &str) -> String {
    let mut parts = label.split('.');
    let top = parts.next().unwrap_or_default();
    let mut maker = parts.next();
    // `kr.co.iniline.x` and `co.uk`-style names put the maker third.
    if top.len() == 2 && matches!(maker, Some("co" | "com" | "or" | "ne")) {
        maker = parts.next();
    }
    let is_label = matches!(top.len(), 2..=4) && parts.next().is_some();
    let Some(maker) = maker.filter(|maker| is_label && !maker.is_empty()) else {
        return label.to_string();
    };
    let mut letters = maker.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// The company in a Developer ID certificate: `Developer ID Application:
/// Docker Inc (9BNSXJN65R)` is "Docker Inc".
pub fn maker_from_authority(authority: &str) -> Option<String> {
    let name = authority
        .strip_prefix("Developer ID Application: ")
        .or_else(|| authority.strip_prefix("Apple Development: "))
        .or_else(|| authority.strip_prefix("Apple Distribution: "))?;
    let name = match name.rfind(" (") {
        Some(at) if name.ends_with(')') => &name[..at],
        _ => name,
    };
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(path: &str) -> String {
        name_from_path(Path::new(path)).unwrap()
    }

    #[test]
    fn an_item_is_named_after_what_a_person_installed() {
        assert_eq!(
            name("/Library/Application Support/raonsecure/TouchEn nxKey/TEK_Daemon"),
            "TouchEn nxKey"
        );
        assert_eq!(
            name("/Library/Application Support/raonsecure/TouchEn nxKey/TEK_UserAgent.app/Contents/MacOS/TEK_UserAgent"),
            "TouchEn nxKey"
        );
        assert_eq!(
            name("/Applications/AhnLab/ASTx/astxAgent.app/Contents/MacOS/astxAgent"),
            "ASTx"
        );
        assert_eq!(
            name("/Applications/Delfino/delfino.app/Contents/MacOS/delfino"),
            "Delfino"
        );
        assert_eq!(
            name("/Users/me/Library/Application Support/Steam/SteamApps/steamclean"),
            "Steam"
        );
        assert_eq!(
            name("/Applications/Zoom.app/Contents/MacOS/zoomAutoUpdate"),
            "Zoom"
        );
        assert_eq!(
            name("/Library/PrivilegedHelperTools/com.docker.vmnetd"),
            "com.docker.vmnetd"
        );
    }

    #[test]
    fn an_item_with_only_a_label_is_named_after_its_maker() {
        assert_eq!(name_from_label("com.docker.vmnetd"), "Docker");
        assert_eq!(name_from_label("kr.co.iniline.crossex-service"), "Iniline");
        assert_eq!(name_from_label("My Agent"), "My Agent");
        assert_eq!(
            name_from_label("homebrew.mxcl.redis"),
            "homebrew.mxcl.redis"
        );
        assert_eq!(name_from_label("com.short"), "com.short");
    }

    #[test]
    fn a_shell_wrapper_belongs_to_the_script_it_runs() {
        assert_eq!(
            telling_path(["/bin/sh", "-c", "/Library/Foo/start"]),
            Some(Path::new("/Library/Foo/start"))
        );
        assert_eq!(
            telling_path(["/usr/bin/caffeinate", "-s"]),
            Some(Path::new("/usr/bin/caffeinate"))
        );
        assert_eq!(telling_path(["node", "server.js"]), None);
    }

    #[test]
    fn a_running_item_is_running_even_when_it_is_off_from_the_next_login() {
        let facts = |loaded, running, disabled| {
            Some(LaunchdFacts {
                loaded,
                running,
                disabled,
            })
        };
        assert_eq!(state_of(facts(true, true, true)), StartupState::Running);
        assert_eq!(state_of(facts(true, false, false)), StartupState::Ready);
        assert_eq!(state_of(facts(false, false, true)), StartupState::Off);
        assert_eq!(
            state_of(facts(false, false, false)),
            StartupState::NotLoaded
        );
        assert_eq!(state_of(None), StartupState::Unknown);
    }

    #[test]
    fn only_a_persons_own_leftover_may_be_removed() {
        use StartupControl as Control;
        use StartupProgram as Program;
        use StartupScope as Scope;
        let control = |scope, program| control_of(scope, program, true, false);
        assert_eq!(control(Scope::Person, Program::Missing), Control::Remove);
        assert_eq!(control(Scope::Person, Program::Unknown), Control::Switch);
        assert_eq!(control(Scope::Shared, Program::Missing), Control::Switch);
        assert_eq!(control(Scope::Shared, Program::Present), Control::Switch);
        for program in [Program::Present, Program::Missing, Program::Unknown] {
            assert_eq!(control(Scope::Computer, program), Control::SystemSettings);
            assert_eq!(control(Scope::App, program), Control::SystemSettings);
        }
        assert_eq!(
            control_of(Scope::Person, Program::Missing, true, true),
            Control::NeatiSettings
        );
        assert_eq!(
            control_of(Scope::Shared, Program::Present, false, false),
            Control::SystemSettings
        );
    }

    #[test]
    fn a_label_that_means_something_else_to_launchd_is_refused() {
        for label in [
            "com.raon.touchen.UserAgent",
            "homebrew.mxcl.postgresql@16",
            "My Agent",
        ] {
            assert!(is_usable_label(label), "{label}");
        }
        for label in ["", "a/b", "-k", "../x", "com.x\ny", "한글"] {
            assert!(!is_usable_label(label), "{label}");
        }
    }

    #[test]
    fn the_maker_is_the_company_without_its_team_id() {
        assert_eq!(
            maker_from_authority("Developer ID Application: RaonSecure Co., Ltd. (9TKT2BJHQF)")
                .as_deref(),
            Some("RaonSecure Co., Ltd.")
        );
        assert_eq!(maker_from_authority("Software Signing"), None);
        assert_eq!(maker_from_authority("Apple Root CA"), None);
    }

    #[test]
    fn an_apple_label_alone_does_not_make_an_item_apples() {
        let apple = |program| is_apple_item("com.apple.updated", Some(program));
        assert!(apple("/System/Library/CoreServices/Updated"));
        assert!(apple("/usr/libexec/updated"));
        for program in [
            "/Users/me/Library/x",
            "/bin/sh",
            "/usr/bin/osascript",
            "/System/../Users/me/x",
            "/Systematic/x",
            "updated",
        ] {
            assert!(!apple(program), "{program}");
        }
        assert!(!is_apple_item("com.apple.updated", None));
        assert!(!is_apple_item("com.other.updated", Some("/usr/libexec/x")));
    }

    #[test]
    fn a_script_text_cannot_name_another_app_as_the_program() {
        let telling = |command: &[&str]| {
            telling_path(command.iter().copied()).map(|path| path.to_string_lossy().into_owned())
        };
        assert_eq!(
            telling(&[
                "/bin/sh",
                "-c",
                "run me",
                "/Applications/Bank.app/Contents/MacOS/Bank"
            ]),
            Some("/bin/sh".to_string())
        );
        assert_eq!(
            telling(&["/bin/sh", "/Library/Foo/start"]),
            Some("/Library/Foo/start".to_string())
        );
    }
}
