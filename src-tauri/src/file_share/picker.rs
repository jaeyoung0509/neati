//! The system dialogs that pick files to share and the folder that receives
//! some. The window never submits a path.

use std::path::PathBuf;

pub trait ShareFilePicker: Send + Sync {
    /// The picked entries; empty when the dialog was closed.
    fn pick(&self) -> Result<Vec<PathBuf>, String>;
}

pub struct NativeShareFilePicker;

impl ShareFilePicker for NativeShareFilePicker {
    fn pick(&self) -> Result<Vec<PathBuf>, String> {
        neati_platform::dialogs::choose(
            neati_platform::dialogs::Choice::Files,
            "Choose files to share",
        )
    }
}

pub trait InboxFolderPicker: Send + Sync {
    /// The picked folder; `None` when the dialog was closed.
    fn pick(&self) -> Result<Option<PathBuf>, String>;
}

pub struct NativeInboxFolderPicker;

impl InboxFolderPicker for NativeInboxFolderPicker {
    fn pick(&self) -> Result<Option<PathBuf>, String> {
        neati_platform::dialogs::choose(
            neati_platform::dialogs::Choice::Folder,
            "Choose where received files go",
        )
        .map(|picked| picked.into_iter().next())
    }
}
