//! The name and the icon of each app the lists show (#643).
//!
//! A window asks with the names its rows have and gets pictures. It never
//! sends a path and never gets one.

use std::sync::{Arc, Mutex, PoisonError};

use neati_platform::PlatformEnvironment;

use crate::app_updates::bundle;
use crate::applications::installed::{AppFolder, InstalledApps};

/// Apps one question may ask about, and names it may try for each.
pub const MAX_APPS: usize = 32;
pub const MAX_NAMES: usize = 4;
/// Longer than any name a list shows.
pub const MAX_NAME_BYTES: usize = 300;

pub struct AppIdentities {
    folders: Vec<AppFolder>,
    apps: Mutex<Option<Arc<InstalledApps>>>,
}

impl AppIdentities {
    /// Reads nothing until somebody asks.
    pub fn new(environment: &PlatformEnvironment) -> Self {
        Self {
            folders: AppFolder::native(environment),
            apps: Mutex::new(None),
        }
    }

    /// The apps on this Mac now. They are read again only after one came, went
    /// or was replaced.
    pub fn current(&self) -> Arc<InstalledApps> {
        let mut apps = self.apps.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = apps.as_ref().filter(|known| known.is_current()) {
            return known.clone();
        }
        let read = Arc::new(InstalledApps::read(&self.folders));
        *apps = Some(read.clone());
        read
    }

    /// The icon of each app asked about, as a data URL. Every app is asked
    /// about with the names it may have, the surest first. `None` when no
    /// installed app has one of them, or when the app has no icon to read.
    pub fn icons(&self, asked: &[Vec<String>]) -> Result<Vec<Option<String>>, String> {
        let fits = asked.len() <= MAX_APPS
            && asked.iter().all(|names| {
                names.len() <= MAX_NAMES && names.iter().all(|name| name.len() <= MAX_NAME_BYTES)
            });
        if !fits {
            return Err("That is more than one question about app icons may ask.".into());
        }
        let apps = self.current();
        Ok(asked
            .iter()
            .map(|names| {
                names
                    .iter()
                    .find_map(|name| apps.bundle_of(name))
                    .and_then(bundle::icon_url)
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use neati_platform::paths::SimulatedPaths;
    use neati_platform::PathFlavor;
    use std::fs;
    use std::path::Path;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

    fn app(folder: &Path, name: &str, id: &str, picture: &str) {
        let inside = folder.join(format!("{name}.app/Contents"));
        fs::create_dir_all(inside.join("Resources")).unwrap();
        fs::write(
            inside.join("Info.plist"),
            format!("<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{id}</string><key>CFBundleIconFile</key><string>Icon</string></dict></plist>"),
        )
        .unwrap();
        let png = [PNG, picture.as_bytes()].concat();
        let entry = [b"ic12", &(png.len() as u32 + 8).to_be_bytes()[..], &png].concat();
        let file = [b"icns", &(entry.len() as u32 + 8).to_be_bytes()[..], &entry].concat();
        fs::write(inside.join("Resources/Icon.icns"), file).unwrap();
    }

    fn url(picture: &str) -> Option<String> {
        use base64::Engine as _;
        let png = [PNG, picture.as_bytes()].concat();
        let text = base64::engine::general_purpose::STANDARD.encode(png);
        Some(format!("data:image/png;base64,{text}"))
    }

    fn identities(folder: &Path) -> AppIdentities {
        AppIdentities::new(
            &PlatformEnvironment::simulated(PathFlavor::Posix)
                .with_roots(Arc::new(SimulatedPaths::new().with_program_files(folder))),
        )
    }

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn each_app_gets_the_icon_of_the_first_name_that_is_installed() {
        let folder = tempfile::tempdir().unwrap();
        app(folder.path(), "Orca", "com.stablyai.orca", "orca");
        app(folder.path(), "Paperboat", "com.example.paperboat", "boat");
        let icons = identities(folder.path())
            .icons(&[
                names(&["com.stablyai.orca.ShipIt", "Orca updater"]),
                names(&["Nobody", "Paperboat (Cache)"]),
                names(&["Nobody"]),
                names(&[]),
                names(&[folder.path().join("Orca.app").to_str().unwrap()]),
            ])
            .unwrap();
        assert_eq!(icons, [url("orca"), url("boat"), None, None, None]);
    }

    #[test]
    fn a_question_has_bounds() {
        let folder = tempfile::tempdir().unwrap();
        let identities = identities(folder.path());
        let ask = |apps: usize, each: usize, length: usize| {
            identities.icons(&vec![vec!["a".repeat(length); each]; apps])
        };
        assert_eq!(
            ask(MAX_APPS, MAX_NAMES, MAX_NAME_BYTES),
            Ok(vec![None; MAX_APPS])
        );
        assert!(ask(MAX_APPS + 1, 1, 1).is_err());
        assert!(ask(1, MAX_NAMES + 1, 1).is_err());
        assert!(ask(1, 1, MAX_NAME_BYTES + 1).is_err());
    }

    #[test]
    fn the_apps_are_read_again_only_after_a_change() {
        let folder = tempfile::tempdir().unwrap();
        app(folder.path(), "Orca", "com.stablyai.orca", "orca");
        let identities = identities(folder.path());
        let first = identities.current();
        assert!(Arc::ptr_eq(&first, &identities.current()));

        app(folder.path(), "Paperboat", "com.example.paperboat", "boat");
        // The folder's time may be as coarse as a second.
        fs::File::open(folder.path())
            .unwrap()
            .set_modified(std::time::SystemTime::UNIX_EPOCH)
            .unwrap();
        assert!(!Arc::ptr_eq(&first, &identities.current()));
        assert_eq!(
            identities.icons(&[names(&["Paperboat"])]).unwrap(),
            [url("boat")]
        );
    }
}
