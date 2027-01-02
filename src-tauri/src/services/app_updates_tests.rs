use super::*;
use neati_platform::PathFlavor;
use std::collections::HashMap;
use std::fs;

#[derive(Default)]
struct FakeWeb {
    answers: HashMap<String, Vec<u8>>,
    asked: Mutex<Vec<String>>,
}

impl PublicWeb for FakeWeb {
    fn fetch(&self, url: &str, _: u64, _: Duration) -> Option<Vec<u8>> {
        self.asked.lock().unwrap().push(url.to_string());
        self.answers.get(url).cloned()
    }
}

type Upgrade = Box<dyn Fn() -> Result<(), String> + Send + Sync>;

struct FakeHomebrew {
    casks: HashSet<String>,
    upgrades: Mutex<Vec<String>>,
    upgrade: Upgrade,
}

impl Homebrew for FakeHomebrew {
    fn installed_casks(&self) -> HashSet<String> {
        self.casks.clone()
    }
    fn upgrade(&self, token: &str) -> Result<(), String> {
        self.upgrades.lock().unwrap().push(token.into());
        (self.upgrade)()
    }
}

struct Running(bool);
impl AppHost for Running {
    fn macos_version(&self) -> Option<String> {
        Some("27.0".into())
    }
    fn is_running(&self, _: &Path) -> bool {
        self.0
    }
}

fn app(folder: &Path, name: &str, id: &str, version: &str, more: &str) -> PathBuf {
    let bundle = folder.join(format!("{name}.app"));
    fs::create_dir_all(bundle.join("Contents")).unwrap();
    fs::write(
        bundle.join("Contents/Info.plist"),
        format!(
            r#"<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>{id}</string><key>CFBundleShortVersionString</key><string>{version}</string>{more}</dict></plist>"#
        ),
    )
    .unwrap();
    bundle
}

const CASKS: &str = r#"[{"token":"tool","version":"2.0","homepage":"https://tool.example.com/","artifacts":[{"uninstall":[{"quit":"com.tool"}]},{"app":["Tool.app"]}]}]"#;

struct Fixture {
    root: tempfile::TempDir,
    web: Arc<FakeWeb>,
    homebrew: Arc<FakeHomebrew>,
    updates: AppUpdates,
}

impl Fixture {
    fn new(
        casks: Option<&str>,
        managed: bool,
        running: bool,
        upgrade: impl Fn(&Path) -> Result<(), String> + Send + Sync + 'static,
    ) -> Self {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().to_path_buf();
        app(&folder, "Tool", "com.tool", "1.0", "");
        let web = Arc::new(FakeWeb {
            answers: casks
                .map(|casks| (catalogue::URL.to_string(), casks.as_bytes().to_vec()))
                .into_iter()
                .chain([(
                    "https://feed.example.com/a.xml".to_string(),
                    br#"<rss><channel><item><enclosure sparkle:version="30" sparkle:shortVersionString="3.0"/></item></channel></rss>"#.to_vec(),
                )])
                .collect(),
            asked: Mutex::default(),
        });
        let upgraded = folder.clone();
        let homebrew = Arc::new(FakeHomebrew {
            casks: managed.then(|| "tool".to_string()).into_iter().collect(),
            upgrades: Mutex::default(),
            upgrade: Box::new(move || upgrade(&upgraded)),
        });
        let environment = Arc::new(
            PlatformEnvironment::simulated(PathFlavor::Posix).with_platform(PlatformKind::Macos),
        );
        let updates = AppUpdates::new(
            environment,
            web.clone(),
            homebrew.clone(),
            Arc::new(Running(running)),
        )
        .with_folders(vec![folder]);
        Self {
            root,
            web,
            homebrew,
            updates,
        }
    }

    fn checked(&self, name: &str) -> AppUpdate {
        let report = self.updates.check().unwrap();
        report
            .apps
            .into_iter()
            .find(|app| app.name == name)
            .unwrap()
    }
}

fn nothing(_: &Path) -> Result<(), String> {
    Ok(())
}

#[test]
fn an_app_with_its_own_feed_opens_to_update() {
    let fixture = Fixture::new(Some(CASKS), false, false, nothing);
    app(
        fixture.root.path(),
        "Fed",
        "com.fed",
        "2.0",
        "<key>SUFeedURL</key><string>https://feed.example.com/a.xml</string>",
    );
    let fed = fixture.checked("Fed");
    assert_eq!(fed.source, UpdateSource::Developer);
    assert_eq!(
        fed.status,
        UpdateStatus::Available {
            version: "3.0".into()
        }
    );
    assert_eq!(
        fixture.updates.destination(&fed.id).unwrap(),
        UpdateDestination::App(fixture.root.path().join("Fed.app"))
    );
    assert!(fixture.updates.upgrade(&fed.id, "3.0").is_err());
    assert!(fixture.homebrew.upgrades.lock().unwrap().is_empty());
}

#[test]
fn apps_another_updater_looks_after_are_not_looked_up() {
    let fixture = Fixture::new(Some(CASKS), false, false, nothing);
    let feed = "<key>SUFeedURL</key><string>https://feed.example.com/a.xml</string>";
    let store = app(fixture.root.path(), "Store", "com.store", "1", feed);
    fs::create_dir_all(store.join("Contents/_MASReceipt")).unwrap();
    fs::write(store.join("Contents/_MASReceipt/receipt"), "x").unwrap();
    app(fixture.root.path(), "Safari", "com.apple.Safari", "1", feed);
    let store = fixture.checked("Store");
    assert_eq!(
        (store.source, store.status),
        (UpdateSource::AppStore, UpdateStatus::Elsewhere)
    );
    assert_eq!(fixture.checked("Safari").source, UpdateSource::Macos);
    let asked = fixture.web.asked.lock().unwrap();
    assert!(asked.iter().all(|url| url == catalogue::URL), "{asked:?}");
}

#[test]
fn homebrew_updates_an_app_and_the_new_version_is_read_from_the_app() {
    let fixture = Fixture::new(Some(CASKS), true, false, |folder| {
        app(folder, "Tool", "com.tool", "2.0", "");
        Ok(())
    });
    let tool = fixture.checked("Tool");
    assert_eq!(tool.step, UpdateStep::Homebrew);
    assert_eq!(
        fixture.updates.upgrade(&tool.id, "1.9").unwrap_err(),
        OLD_LIST
    );
    let AppUpgrade { app, problem } = fixture.updates.upgrade(&tool.id, "2.0").unwrap();
    assert_eq!(problem, None);
    assert_eq!(app.installed_version.as_deref(), Some("2.0"));
    assert_eq!(
        (app.status, app.step),
        (UpdateStatus::Current, UpdateStep::None)
    );
    assert_eq!(*fixture.homebrew.upgrades.lock().unwrap(), ["tool"]);
    assert!(fixture.updates.upgrade(&tool.id, "2.0").is_err());
}

#[test]
fn an_open_or_changed_app_is_left_alone() {
    let open = Fixture::new(Some(CASKS), true, true, nothing);
    let tool = open.checked("Tool");
    assert!(open
        .updates
        .upgrade(&tool.id, "2.0")
        .unwrap_err()
        .contains("Quit Tool"));

    let changed = Fixture::new(Some(CASKS), true, false, nothing);
    let tool = changed.checked("Tool");
    app(changed.root.path(), "Tool", "com.tool", "1.5", "");
    assert_eq!(
        changed.updates.upgrade(&tool.id, "2.0").unwrap_err(),
        OLD_LIST
    );
    for fixture in [open, changed] {
        assert!(fixture.homebrew.upgrades.lock().unwrap().is_empty());
    }
}

#[test]
fn an_update_that_changed_nothing_is_not_called_done() {
    let same = Fixture::new(Some(CASKS), true, false, nothing);
    let tool = same.checked("Tool");
    let after = same.updates.upgrade(&tool.id, "2.0").unwrap();
    assert_eq!(after.app, tool);
    assert!(after.problem.unwrap().contains("still the same"));

    let refused = Fixture::new(Some(CASKS), true, false, |_| Err("refused".into()));
    let tool = refused.checked("Tool");
    let after = refused.updates.upgrade(&tool.id, "2.0").unwrap();
    assert_eq!(after.app, tool);
    assert_eq!(after.problem.as_deref(), Some("refused"));

    let gone = Fixture::new(Some(CASKS), true, false, |folder| {
        fs::remove_dir_all(folder.join("Tool.app")).unwrap();
        Err("stopped".into())
    });
    let tool = gone.checked("Tool");
    let message = gone.updates.upgrade(&tool.id, "2.0").unwrap_err();
    assert!(message.contains("brew reinstall --cask tool"), "{message}");
}

/// A changed version alone used to read as up to date.
#[test]
fn a_version_short_of_the_offered_one_is_shown_and_can_be_tried_again() {
    for stopped in [None, Some("Homebrew stopped: no space left")] {
        let tries = AtomicUsize::new(0);
        let fixture = Fixture::new(Some(CASKS), true, false, move |folder| {
            let first = tries.fetch_add(1, Ordering::Relaxed) == 0;
            let version = if first { "1.5" } else { "2.0" };
            app(folder, "Tool", "com.tool", version, "");
            stopped
                .filter(|_| first)
                .map_or(Ok(()), |reason| Err(reason.to_string()))
        });
        let tool = fixture.checked("Tool");
        let after = fixture.updates.upgrade(&tool.id, "2.0").unwrap();
        assert_eq!(after.app.installed_version.as_deref(), Some("1.5"));
        assert_eq!(after.app.status, tool.status, "2.0 is still to come");
        assert_eq!(after.app.step, UpdateStep::Homebrew);
        let problem = after.problem.unwrap();
        assert!(problem.starts_with("Tool is version 1.5 now, not 2.0."));
        assert!(problem.ends_with(stopped.unwrap_or("2.0.")), "{problem}");

        let again = fixture.updates.upgrade(&tool.id, "2.0").unwrap();
        assert_eq!(again.problem, None);
        assert_eq!(again.app.status, UpdateStatus::Current);
    }
}

#[test]
fn what_homebrew_left_decides_whether_an_app_is_up_to_date() {
    let after = |version: &'static str, outcome: Result<(), String>| {
        let fixture = Fixture::new(Some(CASKS), true, false, move |folder| {
            app(folder, "Tool", "com.tool", version, "");
            outcome.clone()
        });
        let tool = fixture.checked("Tool");
        fixture.updates.upgrade(&tool.id, "2.0").unwrap()
    };
    // Homebrew's own list was newer than the one that was checked.
    assert_eq!(after("2.1", Ok(())).app.status, UpdateStatus::Current);
    // The app is in place; a later step of Homebrew's failed.
    let late = after("2.0", Err("Homebrew stopped: link".into()));
    assert_eq!(
        (late.app.status, late.problem),
        (UpdateStatus::Current, None)
    );
    // Older than before, and a version that cannot be compared.
    let older = after("0.9", Ok(()));
    assert!(matches!(older.app.status, UpdateStatus::Available { .. }));
    assert!(older.problem.unwrap().contains("version 0.9 now"));
    let other = after("2026.1", Ok(()));
    assert!(matches!(other.app.status, UpdateStatus::Unclear { .. }));
    assert_eq!(other.app.step, UpdateStep::None);
    assert!(other.problem.unwrap().contains("version 2026.1 now"));
}

#[test]
fn another_app_in_its_place_is_not_the_update() {
    let fixture = Fixture::new(Some(CASKS), true, false, |folder| {
        app(folder, "Tool", "com.other", "2.0", "");
        Ok(())
    });
    let tool = fixture.checked("Tool");
    let message = fixture.updates.upgrade(&tool.id, "2.0").unwrap_err();
    assert!(
        message.contains("Another app is where Tool was"),
        "{message}"
    );
    // The list still describes the app that was checked, so nothing follows.
    assert_eq!(
        fixture.updates.upgrade(&tool.id, "2.0").unwrap_err(),
        OLD_LIST
    );
    assert_eq!(fixture.homebrew.upgrades.lock().unwrap().len(), 1);
}

#[test]
fn without_the_catalogue_nothing_is_called_current() {
    let fixture = Fixture::new(None, false, false, nothing);
    let report = fixture.updates.check().unwrap();
    assert!(!report.catalogue_read);
    assert!(matches!(
        report.apps[0].status,
        UpdateStatus::Unclear { .. }
    ));
}

#[test]
fn an_app_homebrew_did_not_install_goes_to_its_website() {
    let fixture = Fixture::new(Some(CASKS), false, false, nothing);
    let tool = fixture.checked("Tool");
    assert_eq!(
        fixture.updates.destination(&tool.id).unwrap(),
        UpdateDestination::Website("https://tool.example.com/".into())
    );
    assert!(fixture.updates.destination("other").is_err());
}
