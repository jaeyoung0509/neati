//! App updates, as the window sees them (#610).

use crate::domain::app_updates::{UpdateSource, UpdateStatus, UpdateStep};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AppUpdate {
    /// Names this app to the backend until the next check.
    pub id: String,
    pub name: String,
    pub installed_version: Option<String>,
    pub source: UpdateSource,
    pub status: UpdateStatus,
    pub step: UpdateStep,
}

/// What became of an app Homebrew was asked to update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AppUpgrade {
    /// The app as it is now.
    pub app: AppUpdate,
    /// Why it does not have the offered version; none when it has.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AppUpdateReport {
    pub apps: Vec<AppUpdate>,
    /// Homebrew's catalogue answered. Without it many apps have no source.
    pub catalogue_read: bool,
}
