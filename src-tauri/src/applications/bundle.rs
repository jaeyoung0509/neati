//! What an application bundle says about itself.

use super::*;

#[cfg(not(target_os = "windows"))]
#[derive(Default)]
pub(super) struct BundleMetadata {
    pub(super) display_name: Option<String>,
    pub(super) bundle_id: Option<String>,
    pub(super) version: Option<String>,
    pub(super) executable: Option<String>,
}

#[cfg(not(target_os = "windows"))]
pub(super) struct BundleMetadataObservation {
    pub(super) metadata: BundleMetadata,
    pub(super) incomplete_reason: Option<String>,
}

#[cfg(not(target_os = "windows"))]
pub(super) fn read_bundle_metadata(path: &Path) -> BundleMetadataObservation {
    let plist_path = path.join("Contents/Info.plist");
    match crate::property_list::read(&plist_path) {
        Ok(value) => {
            let Some(dict) = value.as_dictionary() else {
                return BundleMetadataObservation {
                    metadata: BundleMetadata::default(),
                    incomplete_reason: Some(format!(
                        "Info.plist in {} is not a valid dictionary",
                        path.display()
                    )),
                };
            };
            let get = |key: &str| dict.get(key).and_then(Value::as_string).map(str::to_string);
            BundleMetadataObservation {
                metadata: BundleMetadata {
                    display_name: get("CFBundleDisplayName").or_else(|| get("CFBundleName")),
                    bundle_id: get("CFBundleIdentifier"),
                    version: get("CFBundleShortVersionString").or_else(|| get("CFBundleVersion")),
                    executable: get("CFBundleExecutable"),
                },
                incomplete_reason: None,
            }
        }
        Err(err) => {
            let reason = match fs::symlink_metadata(&plist_path) {
                Ok(_) => format!("Failed to parse Info.plist in {}: {err}", path.display()),
                Err(metadata_error) if metadata_error.kind() == std::io::ErrorKind::NotFound => {
                    format!("Missing Info.plist in {}", path.display())
                }
                Err(metadata_error) => format!(
                    "Could not inspect Info.plist in {}: {metadata_error}",
                    path.display()
                ),
            };
            BundleMetadataObservation {
                metadata: BundleMetadata::default(),
                incomplete_reason: Some(reason),
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub(super) fn detect_install_source(path: &Path) -> AppInstallSource {
    let text = path.to_string_lossy();
    if text.contains("/Caskroom/") {
        AppInstallSource::HomebrewCask
    } else {
        AppInstallSource::ApplicationBundle
    }
}

/// The `.app` bundle a path lives inside, if any.
#[cfg(target_os = "macos")]
pub(super) fn app_bundle_of(path: &Path) -> Option<&Path> {
    path.ancestors().find(|ancestor| {
        ancestor
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
    })
}
