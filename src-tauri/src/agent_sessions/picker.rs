//! Native pickers for session bundles (#509).
//!
//! The window never submits a path for a bundle: the person picks it in the
//! system dialog the backend opens, as for developer workspaces and Keep Awake
//! applications. Cancelling a dialog is an empty answer, not an error.

use std::path::PathBuf;

use neati_platform::dialogs::{choose_one, Choice};

/// What the window's bundle workflows ask the system for.
pub trait BundlePicker: Send + Sync {
    /// Where a new bundle should be written.
    fn export_destination(&self) -> Result<Option<PathBuf>, String>;
    /// An existing bundle to import.
    fn bundle_to_import(&self) -> Result<Option<PathBuf>, String>;
    /// A project folder on this Mac, for a remap.
    fn project_folder(&self) -> Result<Option<PathBuf>, String>;
}

/// The system dialogs.
pub struct NativeBundlePicker;

impl BundlePicker for NativeBundlePicker {
    fn export_destination(&self) -> Result<Option<PathBuf>, String> {
        let chosen = choose_one(
            Choice::NewFile("agent-sessions.neati-sessions"),
            "Save the session bundle",
        )?;
        Ok(chosen.map(|path| {
            if path.extension().and_then(|extension| extension.to_str())
                == Some(super::bundle::EXTENSION)
            {
                path
            } else {
                let mut name = path.into_os_string();
                name.push(".");
                name.push(super::bundle::EXTENSION);
                PathBuf::from(name)
            }
        }))
    }

    fn bundle_to_import(&self) -> Result<Option<PathBuf>, String> {
        choose_one(Choice::File, "Choose a neati session bundle")
    }

    fn project_folder(&self) -> Result<Option<PathBuf>, String> {
        choose_one(Choice::Folder, "Choose the project folder on this Mac")
    }
}
