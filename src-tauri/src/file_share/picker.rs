//! The system dialog that picks files to share. The window never submits a
//! path.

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
