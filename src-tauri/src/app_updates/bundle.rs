//! What an installed app says about itself and its updates.

use neati_core::domain::app_updates::{electron, InstalledVersion};
use plist::{Dictionary, Value};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_APPS: usize = 1_024;
const MAX_SETTINGS_BYTES: u64 = 16 * 1024;

/// Where an app's own updater looks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Feed {
    Sparkle(String),
    Electron(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    pub path: PathBuf,
    /// The name in the Finder.
    pub name: String,
    pub bundle_id: Option<String>,
    pub version: InstalledVersion,
    pub feed: Option<Feed>,
    pub from_app_store: bool,
}

/// Apps directly in `folders`, by name. Links are left out: they are another
/// folder's app.
pub fn installed(folders: &[PathBuf]) -> Vec<Bundle> {
    let mut bundles: Vec<Bundle> = folders
        .iter()
        .filter_map(|folder| fs::read_dir(folder).ok())
        .flat_map(|entries| entries.flatten().take(MAX_APPS))
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| read(&entry.path()))
        .collect();
    bundles.sort_by_key(|bundle| bundle.name.to_lowercase());
    bundles
}

pub fn read(path: &Path) -> Option<Bundle> {
    if path.extension()? != "app" {
        return None;
    }
    let name = path.file_stem()?.to_string_lossy().into_owned();
    // An iPhone or iPad app, which only the App Store installs.
    if path.join("Wrapper").is_dir() {
        return Some(Bundle {
            path: path.to_path_buf(),
            name,
            bundle_id: None,
            version: InstalledVersion::default(),
            feed: None,
            from_app_store: true,
        });
    }
    let value = Value::from_file(path.join("Contents/Info.plist")).ok()?;
    let info = value.as_dictionary()?;
    Some(Bundle {
        name,
        bundle_id: text(info, "CFBundleIdentifier"),
        version: InstalledVersion {
            short: text(info, "CFBundleShortVersionString"),
            build: text(info, "CFBundleVersion"),
        },
        feed: feed(path, info),
        from_app_store: path.join("Contents/_MASReceipt/receipt").exists(),
        path: path.to_path_buf(),
    })
}

/// The app's icon file, as PNG bytes.
pub fn icon(path: &Path) -> Option<Vec<u8>> {
    let value = Value::from_file(path.join("Contents/Info.plist")).ok()?;
    let name = text(value.as_dictionary()?, "CFBundleIconFile")?;
    neati_platform::app_facts::icon_png(path, &name)
}

fn feed(path: &Path, info: &Dictionary) -> Option<Feed> {
    if let Some(url) = text(info, "SUFeedURL") {
        return Some(Feed::Sparkle(url));
    }
    let settings = path.join("Contents/Resources/app-update.yml");
    let size = fs::symlink_metadata(&settings).ok()?.len();
    if size > MAX_SETTINGS_BYTES {
        return None;
    }
    electron::feed_url(&fs::read_to_string(settings).ok()?).map(Feed::Electron)
}

fn text(info: &Dictionary, key: &str) -> Option<String> {
    let value = info.get(key)?.as_string()?.trim();
    (!value.is_empty()).then(|| value.to_string())
}
