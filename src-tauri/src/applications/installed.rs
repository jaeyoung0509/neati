//! The apps on this Mac by name and by identifier (#643): what a row calls an
//! app, and where its icon is. It only reads, and no removal relies on it.

use neati_core::domain::app_names;
use neati_platform::PlatformEnvironment;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// More apps than any Mac holds, and more folders than a person sorts them into.
const MAX_APPS: usize = 2_048;
const MAX_FOLDERS: usize = 256;

/// Threads that read what the apps say they are.
const READERS: usize = 4;

/// A folder that holds apps, and whether the folders in it do as well.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppFolder {
    pub path: PathBuf,
    pub nested: bool,
}

impl AppFolder {
    fn nested(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            nested: true,
        }
    }

    fn flat(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            nested: false,
        }
    }

    /// Where apps are on the Mac `environment` describes, the person's own
    /// first. Only a real Mac has the folders that belong to macOS.
    pub fn native(environment: &PlatformEnvironment) -> Vec<Self> {
        let applications = environment.program_files();
        let real = applications.as_deref() == Some(Path::new("/Applications"));
        let mut folders: Vec<Self> = applications
            .into_iter()
            .chain(
                environment
                    .user_home()
                    .map(|home| home.join("Applications")),
            )
            .map(Self::nested)
            .collect();
        if real {
            folders.extend([
                Self::nested("/System/Applications"),
                // Safari, which macOS updates apart from the rest.
                Self::flat("/System/Cryptexes/App/System/Applications"),
                // Finder, the Dock and the other programs macOS always runs.
                Self::flat("/System/Library/CoreServices"),
                Self::flat("/System/Library/CoreServices/Applications"),
            ]);
        }
        folders
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InstalledApp {
    /// The name in the Finder.
    name: String,
    /// What the app calls itself, which the Finder does not always show.
    other_names: Vec<String>,
    bundle_id: Option<String>,
    path: PathBuf,
}

/// Every app found, and how the folders stood when they were read.
#[derive(Debug, Default)]
pub struct InstalledApps {
    apps: Vec<InstalledApp>,
    by_id: HashMap<String, usize>,
    by_name: HashMap<String, usize>,
    folders: Vec<(PathBuf, Option<SystemTime>)>,
}

impl InstalledApps {
    pub fn read(folders: &[AppFolder]) -> Self {
        let mut read = Self::default();
        let mut bundles = Vec::new();
        for folder in folders {
            let below = read.list(&folder.path, folder.nested, &mut bundles);
            for folder in below {
                read.list(&folder, false, &mut bundles);
            }
        }
        read.apps = describe_all(&bundles);
        for (at, app) in read.apps.iter().enumerate() {
            if let Some(id) = &app.bundle_id {
                read.by_id.entry(id.to_ascii_lowercase()).or_insert(at);
            }
            read.by_name.entry(app.name.to_lowercase()).or_insert(at);
        }
        // A name an app only gives itself never hides another app's file name.
        for (at, app) in read.apps.iter().enumerate() {
            let known = app.bundle_id.as_deref().and_then(app_names::known_name);
            for name in app.other_names.iter().map(String::as_str).chain(known) {
                read.by_name.entry(name.to_lowercase()).or_insert(at);
            }
        }
        read
    }

    /// Adds the apps in `folder` to `bundles` and returns the folders in it.
    fn list(&mut self, folder: &Path, nested: bool, bundles: &mut Vec<PathBuf>) -> Vec<PathBuf> {
        // Before the listing, so that an app added meanwhile is found next time.
        self.folders
            .push((folder.to_path_buf(), changed_at(folder)));
        let listed = bundles.len();
        let mut below = Vec::new();
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            // A link is another folder's app.
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let path = entry.path();
            if path.extension().is_some_and(|kind| kind == "app") {
                if bundles.len() < MAX_APPS {
                    bundles.push(path);
                }
            } else if nested
                && self.folders.len() + below.len() < MAX_FOLDERS
                && !entry.file_name().to_string_lossy().starts_with('.')
            {
                below.push(path);
            }
        }
        // The disk lists in any order. Of two apps with one identifier, such as
        // "Orca" and "Orca Beta", the plainest name is the one to show.
        let plainest = |path: &PathBuf| (path.as_os_str().len(), path.clone());
        bundles[listed..].sort_by_cached_key(plainest);
        below.sort();
        below
    }

    /// Whether no app came, went or was replaced since this was read.
    pub fn is_current(&self) -> bool {
        self.folders
            .iter()
            .all(|(folder, changed)| changed_at(folder) == *changed)
    }

    /// The bundle of the app that `shown` names: its name, its identifier, or
    /// either of them with what neati or macOS adds for a piece of the app.
    ///
    /// `shown` is only compared with names that were found here. It never
    /// becomes a path.
    pub fn bundle_of(&self, shown: &str) -> Option<&Path> {
        let named = |name: &str| self.by_name.get(&name.to_lowercase());
        let at = named(shown)
            .or_else(|| {
                app_names::identifiers(shown)
                    .iter()
                    .find_map(|id| self.by_id.get(id))
            })
            .or_else(|| named(app_names::without_piece(shown)))?;
        Some(&self.apps[*at].path)
    }
}

impl app_names::Installed for InstalledApps {
    /// As the Finder writes it.
    fn name_of(&self, id: &str) -> Option<String> {
        self.by_id.get(id).map(|at| self.apps[*at].name.clone())
    }

    fn id_of(&self, name: &str) -> Option<String> {
        let at = self.by_name.get(&name.to_lowercase())?;
        let id = self.apps[*at].bundle_id.as_deref().unwrap_or_default();
        Some(id.to_ascii_lowercase())
    }
}

fn changed_at(folder: &Path) -> Option<SystemTime> {
    fs::metadata(folder).and_then(|facts| facts.modified()).ok()
}

/// Each app in turn, read by threads of its own: a shared pool may be busy
/// measuring a whole disk while a list waits for its pictures.
fn describe_all(bundles: &[PathBuf]) -> Vec<InstalledApp> {
    let each = bundles.len().div_ceil(READERS).max(1);
    std::thread::scope(|scope| {
        let readers: Vec<_> = bundles
            .chunks(each)
            .map(|part| scope.spawn(|| part.iter().map(|path| describe(path)).collect::<Vec<_>>()))
            .collect();
        readers
            .into_iter()
            .flat_map(|reader| reader.join().unwrap_or_default())
            .collect()
    })
}

/// What an app says it is. One whose description cannot be read, such as an
/// iPhone app, still has the name of its file.
fn describe(bundle: &Path) -> InstalledApp {
    let info = crate::property_list::bundle_info(bundle).ok();
    let text = |key: &str| {
        let value = info.as_ref()?.as_dictionary()?.get(key)?.as_string()?;
        (!value.trim().is_empty()).then(|| value.trim().to_string())
    };
    InstalledApp {
        name: bundle
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        other_names: ["CFBundleDisplayName", "CFBundleName"]
            .into_iter()
            .filter_map(text)
            .collect(),
        bundle_id: text("CFBundleIdentifier"),
        path: bundle.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use neati_core::domain::app_names::{folder_name, Installed};
    use neati_platform::paths::SimulatedPaths;
    use neati_platform::PathFlavor;
    use std::sync::Arc;
    use tempfile::TempDir;

    fn nested(path: &Path) -> Vec<AppFolder> {
        vec![AppFolder::nested(path)]
    }

    fn app(folder: &Path, name: &str, id: &str) -> PathBuf {
        let bundle = folder.join(name);
        fs::create_dir_all(bundle.join("Contents")).unwrap();
        let info = format!("<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{id}</string></dict></plist>");
        fs::write(bundle.join("Contents/Info.plist"), info).unwrap();
        bundle
    }

    #[test]
    fn an_app_is_found_by_its_name_its_identifier_and_their_pieces() {
        let folder = TempDir::new().unwrap();
        let bundle = app(folder.path(), "Paperboat.app", "com.example.Paperboat");
        let apps = InstalledApps::read(&nested(folder.path()));
        for shown in [
            "Paperboat",
            "paperboat",
            "Paperboat updater",
            "Paperboat (Code Cache)",
            "com.example.paperboat",
            "com.example.Paperboat.ShipIt",
            "com.example.paperboat.helper.Renderer",
            "group.com.example.paperboat",
        ] {
            assert_eq!(apps.bundle_of(shown), Some(bundle.as_path()), "{shown}");
        }
        for stranger in [
            "Paper",
            "com.example",
            "com.example.other",
            "com",
            "",
            "../Paperboat",
            bundle.to_str().unwrap(),
        ] {
            assert_eq!(apps.bundle_of(stranger), None, "{stranger}");
        }
        assert_eq!(
            apps.name_of("com.example.paperboat").as_deref(),
            Some("Paperboat")
        );
    }

    #[test]
    fn what_an_app_calls_itself_never_hides_another_apps_file_name() {
        let folder = TempDir::new().unwrap();
        // Called "Kite" in the Finder and "Paperboat" by itself.
        let kite = app(folder.path(), "Kite.app", "com.example.kite");
        fs::write(
            kite.join("Contents/Info.plist"),
            r#"<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>com.example.kite</string><key>CFBundleName</key><string>Paperboat</string><key>CFBundleDisplayName</key><string>Kite Desktop</string></dict></plist>"#,
        )
        .unwrap();
        let paperboat = app(folder.path(), "Paperboat.app", "com.example.paperboat");
        let apps = InstalledApps::read(&nested(folder.path()));
        assert_eq!(apps.bundle_of("Paperboat"), Some(paperboat.as_path()));
        assert_eq!(apps.bundle_of("Kite Desktop"), Some(kite.as_path()));
    }

    /// A release and its beta may state the same identifier. The disk lists them
    /// in any order, so the name is tried with many pairs.
    #[test]
    fn of_two_apps_with_one_identifier_the_plainest_name_is_shown() {
        let folder = TempDir::new().unwrap();
        for pair in 0..40 {
            let id = format!("com.example.kite{pair}");
            app(folder.path(), &format!("Kite {pair} Beta.app"), &id);
            app(folder.path(), &format!("Kite {pair}.app"), &id);
        }
        let apps = InstalledApps::read(&nested(folder.path()));
        for pair in 0..40 {
            let id = format!("com.example.kite{pair}");
            assert_eq!(apps.name_of(&id), Some(format!("Kite {pair}")));
            let icon = apps.bundle_of(&id).unwrap();
            assert_eq!(icon, folder.path().join(format!("Kite {pair}.app")));
        }
    }

    /// A folder of somebody else's "Music" is not the installed Music's: it gets
    /// neither its name nor its icon.
    #[test]
    fn a_guessed_name_never_leads_to_the_icon_of_an_installed_app() {
        let folder = TempDir::new().unwrap();
        app(folder.path(), "Kite.app", "io.kite.desktop");
        let apps = InstalledApps::read(&nested(folder.path()));
        assert_eq!(apps.id_of("kite").as_deref(), Some("io.kite.desktop"));
        let named = folder_name("com.othermaker.kite", &apps).unwrap();
        assert_eq!(named.title, "Othermaker (kite)");
        for shown in ["com.othermaker.kite", &named.title, &named.app.unwrap()] {
            assert_eq!(apps.bundle_of(shown), None, "{shown}");
        }
    }

    #[test]
    fn an_app_is_found_by_the_name_neati_knows_it_by() {
        let folder = TempDir::new().unwrap();
        let bundle = app(folder.path(), "zoom.us.app", "us.zoom.xos");
        let apps = InstalledApps::read(&nested(folder.path()));
        assert_eq!(apps.bundle_of("Zoom"), Some(bundle.as_path()));
    }

    #[test]
    fn one_folder_below_is_read_and_nothing_deeper_or_hidden() {
        let folder = TempDir::new().unwrap();
        let suite = app(&folder.path().join("Suite"), "Inner.app", "com.example.in");
        app(
            &folder.path().join("Suite/Deep"),
            "Deep.app",
            "com.example.deep",
        );
        app(
            &folder.path().join(".hidden"),
            "Hidden.app",
            "com.example.hid",
        );
        let apps = InstalledApps::read(&nested(folder.path()));
        assert_eq!(apps.bundle_of("Inner"), Some(suite.as_path()));
        assert_eq!(apps.bundle_of("Deep"), None);
        assert_eq!(apps.bundle_of("Hidden"), None);
        // A helper app inside another app is not an app of its own.
        app(&suite.join("Contents"), "Part.app", "com.example.part");
        let apps = InstalledApps::read(&nested(folder.path()));
        assert_eq!(apps.bundle_of("Part"), None);

        let flat = InstalledApps::read(&[AppFolder::flat(folder.path())]);
        assert_eq!(flat.bundle_of("Inner"), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_not_followed() {
        let (folder, elsewhere) = (TempDir::new().unwrap(), TempDir::new().unwrap());
        let bundle = app(elsewhere.path(), "Outside.app", "com.example.outside");
        std::os::unix::fs::symlink(&bundle, folder.path().join("Outside.app")).unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), folder.path().join("More")).unwrap();
        let apps = InstalledApps::read(&nested(folder.path()));
        assert_eq!(apps.bundle_of("Outside"), None);
    }

    #[test]
    fn a_new_app_makes_the_list_out_of_date() {
        let folder = TempDir::new().unwrap();
        app(&folder.path().join("Suite"), "First.app", "com.example.one");
        let apps = InstalledApps::read(&nested(folder.path()));
        assert!(apps.is_current());
        // A folder's time has a resolution, so it is set to one that differs.
        let suite = fs::File::open(folder.path().join("Suite")).unwrap();
        suite.set_modified(SystemTime::UNIX_EPOCH).unwrap();
        assert!(!apps.is_current());
        // A folder that is not there can appear.
        let later = folder.path().join("later");
        let apps = InstalledApps::read(&nested(&later));
        assert!(apps.is_current());
        fs::create_dir(&later).unwrap();
        assert!(!apps.is_current());
    }

    #[test]
    fn an_app_without_a_readable_description_keeps_its_file_name() {
        let folder = TempDir::new().unwrap();
        let bundle = folder.path().join("Phone.app");
        fs::create_dir_all(bundle.join("Wrapper")).unwrap();
        let apps = InstalledApps::read(&nested(folder.path()));
        assert_eq!(apps.bundle_of("Phone"), Some(bundle.as_path()));
    }

    #[test]
    fn only_a_real_mac_has_the_folders_of_macos() {
        let made_up = PlatformEnvironment::simulated(PathFlavor::Posix).with_roots(Arc::new(
            SimulatedPaths::new()
                .with_home("/Users/me")
                .with_program_files("/made/up/Applications"),
        ));
        assert_eq!(
            AppFolder::native(&made_up),
            [
                AppFolder::nested("/made/up/Applications"),
                AppFolder::nested("/Users/me/Applications"),
            ]
        );
    }
}
