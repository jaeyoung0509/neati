use super::*;
use neati_core::domain::startup::{StartupControl, StartupState};
use std::os::unix::fs::symlink;

struct NoSigner;
impl ProgramSigner for NoSigner {
    fn maker(&self, _: &Path) -> Option<String> {
        None
    }
}

fn agent(folder: &Path, label: &str, program: &Path) -> PathBuf {
    fs::create_dir_all(folder).unwrap();
    let path = folder.join(format!("{label}.plist"));
    fs::write(
        &path,
        format!(
            r#"<plist version="1.0"><dict><key>Label</key><string>{label}</string><key>Program</key><string>{}</string><key>RunAtLoad</key><true/></dict></plist>"#,
            program.display()
        ),
    )
    .unwrap();
    path
}

fn app(folder: &Path, name: &str, id: &str) -> PathBuf {
    let bundle = folder.join(format!("{name}.app"));
    fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
    fs::write(bundle.join("Contents/MacOS/run"), "x").unwrap();
    fs::write(
        bundle.join("Contents/Info.plist"),
        format!(r#"<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>{id}</string></dict></plist>"#),
    )
    .unwrap();
    bundle
}

fn places(root: &Path) -> StartupPlaces {
    StartupPlaces {
        person: Some(root.join("home/Library/LaunchAgents")),
        shared: Some(root.join("Library/LaunchAgents")),
        computer: Some(root.join("Library/LaunchDaemons")),
        applications: vec![root.join("Applications")],
    }
}

fn items(root: &Path) -> Vec<StartupItem> {
    read(&places(root), &Launchd::default(), &NoSigner)
        .records
        .into_iter()
        .map(|record| record.item)
        .collect()
}

#[test]
fn an_item_is_matched_to_the_installed_app_it_belongs_to() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let zoom = app(&root.join("Applications"), "Zoom", "us.zoom.xos");
    agent(
        &root.join("Library/LaunchAgents"),
        "vendor.updater",
        &zoom.join("Contents/MacOS/run"),
    );
    agent(
        &root.join("Library/LaunchDaemons"),
        "us.zoom.xos.helper",
        Path::new("/bin/ls"),
    );
    agent(
        &root.join("Library/LaunchDaemons"),
        "us.zoom.xosother",
        Path::new("/bin/ls"),
    );
    agent(
        &root.join("Library/LaunchDaemons"),
        "com.apple.thing",
        Path::new("/usr/libexec/thing"),
    );
    // Anyone can write Apple's name on an item.
    agent(
        &root.join("Library/LaunchDaemons"),
        "com.apple.fake",
        Path::new("/bin/ls"),
    );

    let found = items(root);
    let owners: Vec<_> = found
        .iter()
        .map(|item| (item.label.as_str(), item.app_name.as_deref()))
        .collect();
    assert_eq!(
        owners,
        [
            ("com.apple.fake", None),
            ("us.zoom.xosother", None),
            ("us.zoom.xos.helper", Some("Zoom")),
            ("vendor.updater", Some("Zoom")),
        ]
    );
    assert_eq!(found[1].state, StartupState::Unknown);
    assert_eq!(found[3].control, StartupControl::Switch);
    assert_eq!(found[2].control, StartupControl::SystemSettings);
}

#[test]
fn a_program_is_gone_only_when_nothing_could_have_hidden_it() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let gone = |path: PathBuf| observe_program(&[path.to_string_lossy().into_owned()]);
    fs::write(root.join("here"), "x").unwrap();
    symlink("/Volumes/not-connected/apps", root.join("disk")).unwrap();
    symlink("/Volumes/not-connected/tool", root.join("tool")).unwrap();

    assert_eq!(gone(root.join("here")), Some(StartupProgram::Present));
    assert_eq!(
        gone(root.join("deleted/tool")),
        Some(StartupProgram::Missing)
    );
    assert_eq!(gone(root.join("disk/tool")), Some(StartupProgram::Unknown));
    assert_eq!(gone(root.join("tool")), Some(StartupProgram::Unknown));
    assert_eq!(
        gone("/Volumes/Backup/tool".into()),
        Some(StartupProgram::Unknown)
    );
    assert_eq!(gone("node".into()), Some(StartupProgram::Unknown));
    assert_eq!(observe_program(&[]), None);
}

#[test]
fn a_placeholder_starts_nothing_and_an_unreadable_file_is_counted() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let agents = root.join("home/Library/LaunchAgents");
    fs::create_dir_all(&agents).unwrap();
    fs::write(
        agents.join("com.google.keystone.agent.plist"),
        r#"<plist version="1.0"><dict/></plist>"#,
    )
    .unwrap();
    fs::write(agents.join("broken.plist"), "").unwrap();

    let read = read(&places(root), &Launchd::default(), &NoSigner);
    assert_eq!(read.unread, 1);
    assert!(read.records.is_empty());
}

#[test]
fn an_apps_own_helper_is_listed_only_when_macos_holds_it() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let rectangle = app(
        &root.join("Applications"),
        "Rectangle",
        "com.knollsoft.Rectangle",
    );
    app(
        &rectangle.join("Contents/Library/LoginItems"),
        "Launcher",
        "com.knollsoft.Launcher",
    );
    assert!(items(root).is_empty());

    let launchd = Launchd {
        person: Some(Domain::stating(&["com.knollsoft.Launcher"], &[])),
        computer: None,
    };
    let held = read(&places(root), &launchd, &NoSigner).records;
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].item.name, "Rectangle");
    assert_eq!(held[0].item.scope, StartupScope::App);
    assert_eq!(held[0].item.control, StartupControl::SystemSettings);
}
