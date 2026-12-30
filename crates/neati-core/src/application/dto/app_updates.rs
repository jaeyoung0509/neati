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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AppUpdateReport {
    pub apps: Vec<AppUpdate>,
    /// Homebrew's catalogue answered. Without it many apps have no source.
    pub catalogue_read: bool,
}
