use super::*;
use crate::developer_tools::homebrew::Outdated;
use crate::models::NeatiSettings;
use neati_platform::path_algebra::PathFlavor;
use std::collections::HashMap;

#[derive(Default)]
struct Brew {
    versions: Mutex<HashMap<String, String>>,
    outdated: Vec<Outdated>,
    unneeded: Mutex<Vec<String>>,
    /// What an upgrade does to the version, or why it fails.
    outcome: Mutex<Option<String>>,
    calls: Mutex<Vec<String>>,
}

impl Formulae for Brew {
    fn is_there(&self) -> bool {
        true
    }
    fn refresh(&self) -> bool {
        false
    }
    fn outdated(&self) -> Result<Vec<Outdated>, String> {
        Ok(self.outdated.clone())
    }
    fn version(&self, name: &str) -> Option<String> {
        lock(&self.versions).get(name).cloned()
    }
    fn asked_for(&self, name: &str) -> bool {
        name == "git"
    }
    fn bytes(&self, _name: &str) -> u64 {
        7
    }
    fn unneeded(&self) -> Result<Vec<String>, String> {
        Ok(lock(&self.unneeded).clone())
    }
    fn upgrade(&self, name: &str) -> Result<(), String> {
        lock(&self.calls).push(format!("upgrade {name}"));
        match lock(&self.outcome).clone() {
            Some(version) => {
                lock(&self.versions).insert(name.to_string(), version);
                Ok(())
            }
            None => Err("Homebrew stopped: no network".to_string()),
        }
    }
    fn remove_unneeded(&self) -> Result<(), String> {
        lock(&self.calls).push("autoremove".to_string());
        lock(&self.unneeded).clear();
        Ok(())
    }
}

#[derive(Default)]
struct Rust {
    toolchains: Mutex<Vec<Toolchain>>,
    overrides: Mutex<Vec<(PathBuf, String)>>,
}

impl Rustup for Rust {
    fn toolchains(&self) -> Result<Option<Vec<Toolchain>>, String> {
        Ok(Some(lock(&self.toolchains).clone()))
    }
    fn overrides(&self) -> Result<Vec<(PathBuf, String)>, String> {
        Ok(lock(&self.overrides).clone())
    }
    fn uninstall(&self, name: &str) -> Result<(), String> {
        let path = lock(&self.toolchains)
            .iter()
            .find(|toolchain| toolchain.name == name)
            .map(|toolchain| toolchain.path.clone())
            .unwrap();
        std::fs::remove_dir_all(path).map_err(|error| error.to_string())
    }
}

fn tools(brew: Arc<Brew>, rust: Arc<Rust>, folders: Vec<String>) -> DeveloperTools {
    DeveloperTools::new(
        Arc::new(PlatformEnvironment::simulated(PathFlavor::Posix)),
        Arc::new(SettingsAuthority::new(NeatiSettings {
            project_folders: folders,
            ..NeatiSettings::default()
        })),
        brew,
        rust,
    )
}

fn outdated(name: &str, pinned: bool) -> Outdated {
    Outdated {
        name: name.into(),
        installed: "1".into(),
        newer: "2".into(),
        pinned,
    }
}

fn brew_with(names: &[&str]) -> Arc<Brew> {
    Arc::new(Brew {
        versions: Mutex::new(
            names
                .iter()
                .map(|name| (name.to_string(), "1".into()))
                .collect(),
        ),
        outdated: names.iter().map(|name| outdated(name, false)).collect(),
        ..Brew::default()
    })
}

#[test]
fn what_the_person_installed_comes_first_and_pins_are_only_counted() {
    let brew = Arc::new(Brew {
        outdated: vec![
            outdated("abseil", false),
            outdated("node", true),
            outdated("git", false),
        ],
        ..Brew::default()
    });
    let report = tools(brew, Arc::default(), vec![]).check().unwrap();
    let names: Vec<_> = report
        .updates
        .iter()
        .map(|tool| tool.name.as_str())
        .collect();
    assert_eq!(names, ["git", "abseil"]);
    assert_eq!(report.pinned, 1);
    assert!(report.homebrew && !report.refreshed);
}

#[test]
fn an_update_is_judged_by_the_version_that_is_there() {
    let brew = brew_with(&["git", "abseil"]);
    let tools = tools(brew.clone(), Arc::default(), vec![]);
    let report = tools.check().unwrap();
    let id = |name: &str| {
        let found = report.updates.iter().find(|tool| tool.name == name);
        found.unwrap().id.clone()
    };

    assert!(tools.upgrade("made-up").is_err());
    assert_eq!(
        tools.upgrade(&id("git")).unwrap_err(),
        "Homebrew stopped: no network"
    );
    *lock(&brew.outcome) = Some("1".into());
    assert!(tools
        .upgrade(&id("git"))
        .unwrap_err()
        .contains("same version"));
    *lock(&brew.outcome) = Some("2".into());
    assert_eq!(tools.upgrade(&id("git")).unwrap(), "2");
    assert_eq!(tools.upgrade(&id("git")).unwrap_err(), OLD_LIST, "once");

    // It came along with git: nothing is asked of Homebrew again.
    lock(&brew.versions).insert("abseil".into(), "2".into());
    let calls = lock(&brew.calls).len();
    assert_eq!(tools.upgrade(&id("abseil")).unwrap(), "2");
    assert_eq!(lock(&brew.calls).len(), calls);
}

#[test]
fn a_version_short_of_the_offered_one_is_not_an_update() {
    let after = |version: &str| {
        let brew = brew_with(&["git"]);
        let tools = tools(brew.clone(), Arc::default(), vec![]);
        let id = tools.check().unwrap().updates[0].id.clone();
        *lock(&brew.outcome) = Some(version.into());
        (tools.upgrade(&id), tools.upgrade(&id).unwrap_err())
    };
    let (short, again) = after("1.5");
    assert!(short
        .unwrap_err()
        .contains("git is version 1.5 now, not 2."));
    assert_eq!(again, OLD_LIST);
    // Homebrew's own list was newer than the one that was checked.
    assert_eq!(after("2.1_1").0.unwrap(), "2.1_1");
}

#[test]
fn unneeded_tools_go_only_as_the_list_that_was_shown() {
    let brew = brew_with(&[]);
    *lock(&brew.unneeded) = vec!["a".into(), "b".into()];
    let tools = tools(brew.clone(), Arc::default(), vec![]);
    let shown = tools.check().unwrap().unneeded.unwrap();
    assert_eq!(shown.tools.iter().map(|tool| tool.bytes).sum::<u64>(), 14);

    lock(&brew.unneeded).push("c".into());
    assert_eq!(tools.remove_unneeded(&shown.id).unwrap_err(), OLD_LIST);
    assert!(lock(&brew.calls).is_empty());

    let shown = tools.check().unwrap().unneeded.unwrap();
    assert_eq!(tools.remove_unneeded(&shown.id).unwrap(), None);
    assert_eq!(
        tools.remove_unneeded(&shown.id).unwrap_err(),
        OLD_LIST,
        "once"
    );
}

#[test]
fn only_a_toolchain_nothing_asks_for_can_go() {
    let home = tempfile::tempdir().unwrap();
    let toolchains = home.path().join("toolchains");
    // Deeper than a group and a project, as in a monorepo.
    let project = home.path().join("code/group/suite/apps/shop");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("rust-toolchain.toml"),
        "[toolchain]\nchannel = \"1.95.0\"",
    )
    .unwrap();
    let rust = Arc::new(Rust::default());
    for (name, default) in [
        ("stable-aarch64-apple-darwin", true),
        ("1.95.0-aarch64-apple-darwin", false),
        ("1.94.0-aarch64-apple-darwin", false),
        ("1.89.0-aarch64-apple-darwin", false),
    ] {
        let path = toolchains.join(name);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("rustc"), "x").unwrap();
        lock(&rust.toolchains).push(Toolchain {
            name: name.into(),
            path,
            default,
        });
    }
    lock(&rust.toolchains).push(Toolchain {
        name: "solana".into(),
        path: home.path().join("elsewhere"),
        default: false,
    });
    let code = home.path().join("code").display().to_string();
    let tools = tools(brew_with(&[]), rust.clone(), vec![code]);

    let shown = tools.toolchains().unwrap();
    let uses: Vec<_> = shown
        .iter()
        .map(|toolchain| toolchain.used_by.clone())
        .collect();
    assert_eq!(
        uses,
        [
            ToolchainUse::Default,
            ToolchainUse::Project {
                name: "shop".into()
            },
            ToolchainUse::Free,
            ToolchainUse::Free,
            ToolchainUse::Linked,
        ]
    );
    assert!(shown[2].bytes > 0);

    for kept in [&shown[0], &shown[1], &shown[4]] {
        assert!(tools.remove_toolchain(&kept.id).is_err());
    }
    // Set for a folder after the list was shown.
    lock(&rust.overrides).push((PathBuf::from("/x"), shown[3].name.clone()));
    assert!(tools
        .remove_toolchain(&shown[3].id)
        .unwrap_err()
        .contains("in use now"));

    tools.remove_toolchain(&shown[2].id).unwrap();
    assert!(!toolchains.join(&shown[2].name).exists());
    assert!(toolchains.join(&shown[3].name).exists());
    assert!(tools.remove_toolchain(&shown[2].id).is_err());
}

/// One toolchain nobody is known to ask for, with the folders that were saved.
fn one_old_toolchain(home: &std::path::Path, saved: Vec<PathBuf>) -> (DeveloperTools, PathBuf) {
    let rust = Arc::new(Rust::default());
    let path = home.join("toolchains/1.94.0-aarch64-apple-darwin");
    std::fs::create_dir_all(&path).unwrap();
    lock(&rust.toolchains).push(Toolchain {
        name: "1.94.0-aarch64-apple-darwin".into(),
        path: path.clone(),
        default: false,
    });
    let saved = saved
        .iter()
        .map(|folder| folder.display().to_string())
        .collect();
    (tools(brew_with(&[]), rust, saved), path)
}

#[test]
fn a_toolchain_stays_when_not_every_project_was_looked_at() {
    let home = tempfile::tempdir().unwrap();
    let code = home.path().join("code");
    std::fs::create_dir_all(&code).unwrap();
    // The second one is on a disk that is not connected.
    let saved = vec![code, home.path().join("Volumes/work")];
    let (tools, path) = one_old_toolchain(home.path(), saved);
    let shown = tools.toolchains().unwrap();
    assert_eq!(shown[0].used_by, ToolchainUse::Unknown);
    assert!(tools
        .remove_toolchain(&shown[0].id)
        .unwrap_err()
        .contains("Not every project"));
    assert!(path.exists());
}

#[test]
fn a_toolchain_stays_when_a_project_becomes_unreadable_after_it_was_shown() {
    let home = tempfile::tempdir().unwrap();
    let project = home.path().join("code/shop");
    std::fs::create_dir_all(&project).unwrap();
    let (tools, path) = one_old_toolchain(home.path(), vec![home.path().join("code")]);
    let shown = tools.toolchains().unwrap();
    assert_eq!(shown[0].used_by, ToolchainUse::Free);
    std::fs::write(project.join("rust-toolchain.toml"), "[toolchain\n").unwrap();
    assert!(tools.remove_toolchain(&shown[0].id).is_err());
    assert!(path.exists());
}

#[test]
fn without_a_saved_folder_nobody_was_asked() {
    let home = tempfile::tempdir().unwrap();
    let (tools, path) = one_old_toolchain(home.path(), vec![]);
    let shown = tools.toolchains().unwrap();
    assert_eq!(shown[0].used_by, ToolchainUse::NoFolders);
    assert!(tools
        .remove_toolchain(&shown[0].id)
        .unwrap_err()
        .contains("No project folder"));
    assert!(path.exists());
}
