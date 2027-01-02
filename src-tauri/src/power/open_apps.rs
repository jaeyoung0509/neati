//! The apps that are open right now, as choices for Keep awake (#640).
//!
//! An app is open when its own program runs: a rule matches exactly that file,
//! and a widget or an updater left over from an app would otherwise offer a
//! choice that never applies.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use neati_platform::PlatformEnvironment;

use crate::models::SelectedApplication;
use crate::process_list::outermost_app;

/// More would be a list and not a choice. Every other app is behind the picker.
const MOST_APPS: usize = 40;

/// What a bundle says about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct AppFacts {
    pub executable: Option<String>,
    /// It has no window of its own: a menu bar tool or a service, which is
    /// always open and so says nothing about the person's work.
    pub in_background: bool,
    pub is_neati: bool,
}

/// Reads the process list once. Windows has no folder that holds every app, so
/// there the picker stays the only way.
pub fn open_applications(
    environment: &PlatformEnvironment,
) -> Result<Vec<SelectedApplication>, String> {
    if environment.flavor().is_windows() {
        return Ok(Vec::new());
    }
    let programs = crate::process_list::running_programs()
        .ok_or("The open apps could not be read.")?
        .into_iter()
        .map(crate::models::as_the_person_finds_it)
        .collect::<Vec<_>>();
    let folders = application_folders(environment)
        .into_iter()
        .chain([PathBuf::from("/System/Applications")])
        .collect::<Vec<_>>();
    Ok(among(&programs, &folders, read_facts))
}

/// Where a person's apps are. The ones that came with macOS lie elsewhere.
pub(crate) fn application_folders(environment: &PlatformEnvironment) -> Vec<PathBuf> {
    environment
        .program_files()
        .into_iter()
        .chain(
            environment
                .user_home()
                .map(|home| home.join("Applications")),
        )
        .collect()
}

fn among(
    programs: &[PathBuf],
    folders: &[PathBuf],
    facts: impl Fn(&Path) -> Option<AppFacts>,
) -> Vec<SelectedApplication> {
    let mut apps = BTreeMap::new();
    for program in programs {
        let Some(bundle) = outermost_app(program) else {
            continue;
        };
        // Only a program directly in here can be the app's own one, so a
        // helper costs no read of the bundle.
        if program.parent() != Some(&bundle.join("Contents").join("MacOS"))
            || !folders.iter().any(|folder| bundle.starts_with(folder))
        {
            continue;
        }
        let (Some(name), Some(executable)) = (text(bundle.file_stem()), text(program.file_name()))
        else {
            continue;
        };
        let Some(facts) = facts(&bundle) else {
            continue;
        };
        if facts.in_background
            || facts.is_neati
            || facts.executable.as_deref() != Some(executable.as_str())
        {
            continue;
        }
        let path = bundle.to_string_lossy().into_owned();
        apps.insert(
            (name.to_lowercase(), path.clone()),
            SelectedApplication {
                name,
                executable_pattern: executable,
                path,
            },
        );
    }
    apps.into_values().take(MOST_APPS).collect()
}

fn text(name: Option<&std::ffi::OsStr>) -> Option<String> {
    name?.to_str().map(str::to_owned)
}

#[cfg(not(target_os = "windows"))]
pub(super) fn read_facts(bundle: &Path) -> Option<AppFacts> {
    let value = crate::property_list::bundle_info(bundle).ok()?;
    let info = value.as_dictionary()?;
    let says = |key: &str| info.get(key).and_then(plist::Value::as_string);
    let name = bundle.file_stem()?.to_str()?;
    Some(AppFacts {
        executable: says("CFBundleExecutable")
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned),
        in_background: ["LSUIElement", "LSBackgroundOnly"]
            .into_iter()
            .any(|key| info.get(key).is_some_and(is_yes)),
        is_neati: crate::applications::is_neati_identity(name, says("CFBundleIdentifier")),
    })
}

#[cfg(target_os = "windows")]
pub(super) fn read_facts(_bundle: &Path) -> Option<AppFacts> {
    None
}

/// Apps write this as a truth value, as `1` and as the text `"1"` or `"YES"`.
#[cfg(not(target_os = "windows"))]
fn is_yes(value: &plist::Value) -> bool {
    match value {
        plist::Value::Boolean(yes) => *yes,
        plist::Value::Integer(number) => number.as_signed() == Some(1),
        plist::Value::String(text) => {
            matches!(text.trim(), "1") || text.trim().eq_ignore_ascii_case("yes")
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(executable: &str) -> AppFacts {
        AppFacts {
            executable: Some(executable.to_owned()),
            ..AppFacts::default()
        }
    }

    fn names(programs: &[&str], facts: impl Fn(&Path) -> Option<AppFacts>) -> Vec<String> {
        let programs: Vec<PathBuf> = programs.iter().map(PathBuf::from).collect();
        let folders = [
            PathBuf::from("/Applications"),
            PathBuf::from("/System/Applications"),
            PathBuf::from("/Users/someone/Applications"),
        ];
        among(&programs, &folders, facts)
            .into_iter()
            .map(|app| app.name)
            .collect()
    }

    #[test]
    fn every_open_app_is_offered_once_in_the_order_of_the_alphabet() {
        let found = names(
            &[
                "/System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal",
                "/Applications/zoom.us.app/Contents/MacOS/zoom.us",
                "/Users/someone/Applications/Notes Web.app/Contents/MacOS/app_mode_loader",
                "/Applications/Blender.app/Contents/MacOS/Blender",
                "/Applications/Blender.app/Contents/MacOS/Blender",
            ],
            |bundle| {
                Some(window(match bundle.file_stem()?.to_str()? {
                    "Notes Web" => "app_mode_loader",
                    "Terminal" => "Terminal",
                    "Blender" => "Blender",
                    _ => "zoom.us",
                }))
            },
        );
        assert_eq!(found, ["Blender", "Notes Web", "Terminal", "zoom.us"]);
    }

    /// A rule matches `Contents/MacOS/<executable>` and nothing else, so what
    /// is offered here has to match it.
    #[test]
    fn what_is_offered_is_what_a_rule_matches() {
        let program = PathBuf::from("/Applications/Warp.app/Contents/MacOS/stable");
        let found = among(
            std::slice::from_ref(&program),
            &[PathBuf::from("/Applications")],
            |_| Some(window("stable")),
        );
        let [app] = found.as_slice() else {
            panic!("one app is open: {found:?}");
        };
        let identity = crate::models::ApplicationIdentity {
            display_name: app.name.clone(),
            executable_name: app.executable_pattern.clone(),
            path: app.path.clone(),
        };
        assert!(
            crate::power::KeepAwakeManager::application_executable_path_matches(
                &identity, &program
            )
        );
    }

    #[test]
    fn what_only_runs_behind_an_app_is_not_an_open_app() {
        let programs = [
            // A helper and a widget, without the app itself.
            "/Applications/Code.app/Contents/Frameworks/Code Helper.app/Contents/MacOS/Code Helper",
            "/Applications/Notes.app/Contents/PlugIns/Widget.appex/Contents/MacOS/Widget",
            // Another program of the same bundle.
            "/Applications/Cloud.app/Contents/MacOS/updater",
            // Not in a folder for apps.
            "/Users/someone/project/target/Try.app/Contents/MacOS/Try",
            "/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder",
            "/usr/libexec/rapportd",
        ];
        let facts = |_: &Path| Some(window("Cloud"));
        assert!(names(&programs, facts).is_empty());
    }

    #[test]
    fn background_apps_neati_and_unreadable_bundles_are_left_out() {
        let programs = ["/Applications/Tool.app/Contents/MacOS/Tool"];
        let with = |change: fn(&mut AppFacts)| {
            let mut facts = window("Tool");
            change(&mut facts);
            names(&programs, |_| Some(facts.clone()))
        };
        assert_eq!(with(|_| {}), ["Tool"]);
        assert!(with(|facts| facts.in_background = true).is_empty());
        assert!(with(|facts| facts.is_neati = true).is_empty());
        assert!(with(|facts| facts.executable = None).is_empty());
        assert!(names(&programs, |_| None).is_empty());
    }

    #[test]
    fn the_choice_stays_short() {
        let programs: Vec<String> = (0..200)
            .map(|index| format!("/Applications/App {index:03}.app/Contents/MacOS/App"))
            .collect();
        let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
        let found = names(&programs, |_| Some(window("App")));
        assert_eq!(found.len(), MOST_APPS);
        assert_eq!(found[0], "App 000");
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_bundle_says_what_it_is() {
        let folder = tempfile::tempdir().unwrap();
        let facts = |entries: &[(&str, plist::Value)]| {
            let bundle = folder.path().join("Tool.app");
            std::fs::create_dir_all(bundle.join("Contents")).unwrap();
            let info: plist::Dictionary = entries
                .iter()
                .map(|(key, value)| ((*key).to_owned(), value.clone()))
                .collect();
            plist::Value::Dictionary(info)
                .to_file_xml(bundle.join("Contents/Info.plist"))
                .unwrap();
            read_facts(&bundle).unwrap()
        };
        let executable = || ("CFBundleExecutable", plist::Value::from("Tool"));
        assert_eq!(facts(&[executable()]), window("Tool"));
        assert_eq!(facts(&[]).executable, None);
        for yes in [
            plist::Value::from(true),
            plist::Value::from(1),
            plist::Value::from("1"),
            plist::Value::from("YES"),
        ] {
            assert!(facts(&[executable(), ("LSUIElement", yes)]).in_background);
        }
        for no in [plist::Value::from(false), plist::Value::from("0")] {
            assert!(!facts(&[executable(), ("LSBackgroundOnly", no)]).in_background);
        }
        let neati = (
            "CFBundleIdentifier",
            plist::Value::from("com.neati.desktop"),
        );
        assert!(facts(&[executable(), neati]).is_neati);
        assert_eq!(read_facts(&folder.path().join("Gone.app")), None);
    }
}
