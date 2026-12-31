//! What opens at login: one list, and one change at a time (#611).
//!
//! The window sends an id from the list it was shown. Turning an item off is
//! reversible and deletes nothing. The only file ever removed is a leftover in
//! the person's own LaunchAgents folder, and every fact that made it one is
//! read again right before it goes.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use neati_core::domain::identity::ReviewedFileIdentity;
use neati_core::domain::startup::{state_of, LaunchdFacts, StartupProgram, StartupState};
use neati_platform::{PlatformEnvironment, RemovalBackend};

use crate::large_files::identity_from_path;
use crate::models::{StartupControl, StartupInventory, StartupItem, StartupScope};
use crate::safety::SymlinkGuard;
use crate::startup_items::definition;
use crate::startup_items::inventory::{self, observe_program, StartupPlaces, StartupRecord};
use crate::startup_items::launchd::LaunchControl;
use crate::startup_items::signer::ProgramSigner;

/// Two seconds in all.
const SETTLE_READS: u32 = 8;
const SETTLE_PAUSE: Duration = Duration::from_millis(250);
const UNKNOWN_ITEM: &str = "This list is out of date. Refresh it and try again.";

pub struct StartupItems {
    environment: Arc<PlatformEnvironment>,
    places: StartupPlaces,
    launchd: Arc<dyn LaunchControl>,
    signer: Arc<dyn ProgramSigner>,
    removal: Arc<dyn RemovalBackend>,
    /// The last list shown. Ids are new every time, so an old one finds nothing.
    shown: Mutex<Vec<StartupRecord>>,
    /// One change at a time, so two answers cannot cross.
    changing: Mutex<()>,
}

impl StartupItems {
    pub fn new(
        environment: Arc<PlatformEnvironment>,
        launchd: Arc<dyn LaunchControl>,
        signer: Arc<dyn ProgramSigner>,
        removal: Arc<dyn RemovalBackend>,
    ) -> Self {
        Self {
            places: StartupPlaces::native(&environment),
            environment,
            launchd,
            signer,
            removal,
            shown: Mutex::new(Vec::new()),
            changing: Mutex::new(()),
        }
    }

    #[cfg(test)]
    fn with_places(mut self, places: StartupPlaces) -> Self {
        self.places = places;
        self
    }

    /// Reads the list again. Blocks for the signatures.
    pub fn list(&self) -> Result<StartupInventory, String> {
        if self.environment.platform() != crate::models::PlatformKind::Macos {
            return Err("What opens at login can be read only on macOS.".to_string());
        }
        let launchd = self.launchd.observe();
        let read = inventory::read(&self.places, &launchd, self.signer.as_ref());
        let items = read
            .records
            .iter()
            .map(|record| self.shown_item(record.item.clone()))
            .collect();
        *self.shown() = read.records;
        Ok(StartupInventory {
            items,
            unread: read.unread,
            state_known: launchd.person.is_some() && launchd.computer.is_some(),
        })
    }

    /// Turns one item off or on and answers with what macOS then says.
    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<StartupItem, String> {
        let _changing = lock(&self.changing);
        let record = self.record(id)?;
        if record.item.control != StartupControl::Switch {
            return Err("neati can’t change this one. Use System Settings.".to_string());
        }
        // The file may have been replaced by another program's since it was read.
        if definition::read(&record.path)
            .map(|found| found.label)
            .as_deref()
            != Some(record.item.label.as_str())
        {
            return Err(UNKNOWN_ITEM.to_string());
        }
        if enabled {
            self.launchd.turn_on(&record.item.label, &record.path)?;
        } else {
            self.launchd.turn_off(&record.item.label)?;
        }
        let facts = self.settled(&record.item.label, enabled);
        let mut item = record.item;
        item.state = state_of(facts);
        if let Some(shown) = self.shown().iter_mut().find(|shown| shown.item.id == id) {
            shown.item.state = item.state;
        }
        Ok(self.shown_item(item))
    }

    /// The item as it leaves for the window: without the person's own name.
    fn shown_item(&self, mut item: StartupItem) -> StartupItem {
        let home = self.environment.user_home();
        if let (Some(path), Some(home)) = (&mut item.program_path, home) {
            if let Ok(inside) = Path::new(path.as_str()).strip_prefix(home) {
                *path = format!("~/{}", inside.display());
            }
        }
        item
    }

    /// launchd stops and starts things in its own time, so it gets a moment
    /// before its answer counts.
    fn settled(&self, label: &str, enabled: bool) -> Option<LaunchdFacts> {
        let mut left = SETTLE_READS;
        loop {
            let facts = self
                .launchd
                .observe()
                .person
                .map(|domain| domain.facts(label));
            left -= 1;
            if left == 0 || facts.is_none_or(|facts| facts.loaded == enabled) {
                return facts;
            }
            std::thread::sleep(SETTLE_PAUSE);
        }
    }

    /// Permanently removes one leftover file.
    pub fn remove_leftover(&self, id: &str) -> Result<(), String> {
        let _changing = lock(&self.changing);
        let record = self.record(id)?;
        if record.item.control != StartupControl::Remove {
            return Err("Only a leftover can be removed here.".to_string());
        }
        if record.item.state == StartupState::Running {
            return Err("It is still running. Restart this Mac, then try again.".to_string());
        }
        let identity = record.identity.clone().ok_or(UNKNOWN_ITEM)?;
        self.recheck_leftover(&record, &identity)?;
        self.launchd.forget(&record.item.label);
        self.removal
            .remove_checked(&record.path, identity.entity(), &|_| {
                self.recheck_leftover(&record, &identity)
            })
            .map_err(|error| {
                crate::diagnostics::log_error("startup-items", "a leftover was not removed");
                format!("The leftover was not removed: {error}")
            })?;
        self.shown().retain(|shown| shown.item.id != id);
        Ok(())
    }

    /// The file to show in the Finder.
    pub fn location(&self, id: &str) -> Result<PathBuf, String> {
        self.record(id).map(|record| record.path)
    }

    fn recheck_leftover(
        &self,
        record: &StartupRecord,
        identity: &ReviewedFileIdentity,
    ) -> Result<(), String> {
        let changed = || "This file changed since it was read. Refresh the list.".to_string();
        let in_own_folder = record.item.scope == StartupScope::Person
            && self.places.person.as_deref() == record.path.parent();
        if !in_own_folder
            || SymlinkGuard::validate_anchored_path(&record.path, &self.environment).is_err()
            || identity_from_path(&record.path).as_ref() != Some(identity)
        {
            return Err(changed());
        }
        let found = definition::read(&record.path).ok_or_else(changed)?;
        if observe_program(&found.command) != Some(StartupProgram::Missing) {
            return Err("Its program is back, so the file was kept.".to_string());
        }
        Ok(())
    }

    fn record(&self, id: &str) -> Result<StartupRecord, String> {
        self.shown()
            .iter()
            .find(|record| record.item.id == id)
            .cloned()
            .ok_or_else(|| UNKNOWN_ITEM.to_string())
    }

    fn shown(&self) -> MutexGuard<'_, Vec<StartupRecord>> {
        lock(&self.shown)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // Both hold nothing a panic could leave half done.
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Shows the file that registers an item.
pub fn reveal(path: &Path) -> Result<(), String> {
    use neati_platform::SystemActionProvider;
    neati_platform::NativeSystemActions::new().reveal_path(path)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::startup_items::launchd::{Domain, Launchd};
    use neati_platform::{MockRemovalBackend, NativeRemovalBackend, PathFlavor};
    use std::fs;

    #[derive(Default)]
    struct FakeLaunchd {
        off: Mutex<Vec<String>>,
        calls: Mutex<Vec<String>>,
        refuses: bool,
    }

    impl LaunchControl for FakeLaunchd {
        fn observe(&self) -> Launchd {
            let off = self.off.lock().unwrap().clone();
            Launchd {
                person: Some(Domain::stating(&["com.gone", "com.here"], &off)),
                computer: Some(Domain::default()),
            }
        }
        fn turn_off(&self, label: &str) -> Result<(), String> {
            if self.refuses {
                return Err("refused".into());
            }
            self.calls.lock().unwrap().push(format!("off {label}"));
            self.off.lock().unwrap().push(label.into());
            Ok(())
        }
        fn turn_on(&self, label: &str, _: &Path) -> Result<(), String> {
            self.calls.lock().unwrap().push(format!("on {label}"));
            self.off.lock().unwrap().retain(|off| off != label);
            Ok(())
        }
        fn forget(&self, label: &str) {
            self.calls.lock().unwrap().push(format!("forget {label}"));
        }
    }

    struct NoSigner;
    impl ProgramSigner for NoSigner {
        fn maker(&self, _: &Path) -> Option<String> {
            None
        }
    }

    struct Fixture {
        home: tempfile::TempDir,
        launchd: Arc<FakeLaunchd>,
        items: StartupItems,
    }

    fn fixture(removal: Arc<dyn RemovalBackend>, launchd: FakeLaunchd) -> Fixture {
        let home = tempfile::tempdir().unwrap();
        // The system temporary folder is reached through a link on macOS.
        let root = home.path().canonicalize().unwrap();
        let environment = Arc::new(
            PlatformEnvironment::simulated(PathFlavor::Posix)
                .with_platform(crate::models::PlatformKind::Macos)
                .with_home(&root),
        );
        let agents = root.join("Library/LaunchAgents");
        fs::create_dir_all(&agents).unwrap();
        fs::write(root.join("tool"), "x").unwrap();
        for (label, program) in [("com.gone", "deleted/tool"), ("com.here", "tool")] {
            fs::write(
                agents.join(format!("{label}.plist")),
                format!(
                    r#"<plist version="1.0"><dict><key>Label</key><string>{label}</string><key>Program</key><string>{}</string></dict></plist>"#,
                    root.join(program).display()
                ),
            )
            .unwrap();
        }
        let launchd = Arc::new(launchd);
        let items = StartupItems::new(environment, launchd.clone(), Arc::new(NoSigner), removal)
            .with_places(StartupPlaces {
                person: Some(agents),
                ..StartupPlaces::default()
            });
        Fixture {
            home,
            launchd,
            items,
        }
    }

    fn id(inventory: &StartupInventory, label: &str) -> String {
        let item = inventory.items.iter().find(|item| item.label == label);
        item.unwrap().id.clone()
    }

    #[test]
    fn turning_off_and_on_deletes_nothing_and_reports_what_macos_says() {
        let removal = Arc::new(MockRemovalBackend::new());
        let fixture = fixture(removal.clone(), FakeLaunchd::default());
        let shown = fixture.items.list().unwrap();
        let here = id(&shown, "com.here");
        let item = shown.items.iter().find(|item| item.id == here).unwrap();
        assert_eq!(item.program_path.as_deref(), Some("~/tool"));

        let off = fixture.items.set_enabled(&here, false).unwrap();
        assert_eq!(off.state, StartupState::Off);
        let on = fixture.items.set_enabled(&here, true).unwrap();
        assert_eq!(on.state, StartupState::Ready);
        assert_eq!(
            *fixture.launchd.calls.lock().unwrap(),
            ["off com.here", "on com.here"]
        );
        assert!(removal.removed().is_empty());
    }

    #[test]
    fn a_leftover_is_removed_once_and_nothing_else_can_be() {
        let fixture = fixture(Arc::new(NativeRemovalBackend), FakeLaunchd::default());
        let inventory = fixture.items.list().unwrap();
        let agents = fixture.home.path().join("Library/LaunchAgents");
        let (gone, here) = (id(&inventory, "com.gone"), id(&inventory, "com.here"));

        assert!(fixture.items.remove_leftover(&here).is_err());
        assert!(fixture.items.set_enabled(&gone, false).is_err());
        fixture.items.remove_leftover(&gone).unwrap();
        assert!(!agents.join("com.gone.plist").exists());
        assert!(agents.join("com.here.plist").exists());
        assert_eq!(*fixture.launchd.calls.lock().unwrap(), ["forget com.gone"]);
        assert_eq!(
            fixture.items.remove_leftover(&gone).unwrap_err(),
            UNKNOWN_ITEM
        );
    }

    #[test]
    fn a_leftover_whose_program_came_back_is_kept() {
        let removal = Arc::new(MockRemovalBackend::new());
        let fixture = fixture(removal.clone(), FakeLaunchd::default());
        let gone = id(&fixture.items.list().unwrap(), "com.gone");
        fs::create_dir(fixture.home.path().join("deleted")).unwrap();
        fs::write(fixture.home.path().join("deleted/tool"), "x").unwrap();

        assert!(fixture
            .items
            .remove_leftover(&gone)
            .unwrap_err()
            .contains("back"));
        assert!(removal.removed().is_empty());
        assert!(fixture.launchd.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn a_replaced_file_is_neither_removed_nor_switched() {
        let removal = Arc::new(MockRemovalBackend::new());
        let fixture = fixture(removal.clone(), FakeLaunchd::default());
        let inventory = fixture.items.list().unwrap();
        let agents = fixture.home.path().join("Library/LaunchAgents");
        for label in ["com.gone", "com.here"] {
            let path = agents.join(format!("{label}.plist"));
            fs::remove_file(&path).unwrap();
            fs::write(&path, r#"<plist version="1.0"><dict><key>Label</key><string>com.other</string><key>Program</key><string>/nowhere/at/all</string></dict></plist>"#).unwrap();
        }
        assert!(fixture
            .items
            .remove_leftover(&id(&inventory, "com.gone"))
            .is_err());
        assert!(fixture
            .items
            .set_enabled(&id(&inventory, "com.here"), false)
            .is_err());
        assert!(removal.removed().is_empty());
        assert!(fixture.launchd.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn a_refusal_reaches_the_person_and_an_old_id_finds_nothing() {
        let launchd = FakeLaunchd {
            refuses: true,
            ..FakeLaunchd::default()
        };
        let fixture = fixture(Arc::new(MockRemovalBackend::new()), launchd);
        let old = id(&fixture.items.list().unwrap(), "com.here");
        assert_eq!(
            fixture.items.set_enabled(&old, false).unwrap_err(),
            "refused"
        );
        fixture.items.list().unwrap();
        assert_eq!(
            fixture.items.set_enabled(&old, false).unwrap_err(),
            UNKNOWN_ITEM
        );
    }
}
