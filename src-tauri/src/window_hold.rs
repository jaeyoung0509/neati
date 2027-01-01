//! Keeps the main window while it runs a clean (#633).
//!
//! Closing the main window releases it and its memory. While something is
//! being removed it is only hidden, so the run finishes and its result waits
//! for the person. macOS suspends the page of a hidden window after a few
//! seconds, which would stop the run halfway, so `tauri.conf.json` turns that
//! off for the main window (`backgroundThrottling`). WebKit reads the choice
//! only when it creates the page, so it cannot be made for a clean alone.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::Manager;

/// Whether the main window still runs a clean.
///
/// The window drives one Clean from its first removal to its report, and the
/// work between two removals holds no lock the shell could see.
#[derive(Default)]
pub struct MainWindowWork(AtomicBool);

impl MainWindowWork {
    fn is_working(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    pub(crate) fn set(&self, working: bool) {
        self.0.store(working, Ordering::SeqCst);
    }
}

/// What a request to close the main window does.
pub(crate) fn close_main_window(window: &tauri::Window, api: &tauri::CloseRequestApi) {
    let app = window.app_handle();
    let working = app.state::<MainWindowWork>().is_working()
        || app
            .state::<crate::commands::DesktopState>()
            .cleanup
            .is_removing();
    if working {
        api.prevent_close();
        let _ = window.hide();
    }
}
