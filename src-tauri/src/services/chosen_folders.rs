//! Folders the person chose, so a request from the window can name no other.
//!
//! A path the window sends back is only an echo: it counts when a system
//! dialog returned it, neati suggested it, or it was accepted before.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Far more than one run of the app adds; the oldest go first.
const MAX_CHOSEN: usize = 512;

#[derive(Debug, Default)]
pub struct ChosenFolders(Mutex<VecDeque<PathBuf>>);

impl ChosenFolders {
    pub fn add(&self, folder: impl Into<PathBuf>) {
        let folder = folder.into();
        let mut folders = self.lock();
        folders.retain(|known| *known != folder);
        if folders.len() == MAX_CHOSEN {
            folders.pop_front();
        }
        folders.push_back(folder);
    }

    pub fn contains(&self, folder: impl AsRef<Path>) -> bool {
        self.lock().iter().any(|known| known == folder.as_ref())
    }

    /// Losing the list only means that a folder has to be chosen again.
    fn lock(&self) -> std::sync::MutexGuard<'_, VecDeque<PathBuf>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_chosen_folder_counts_and_the_oldest_leave_first() {
        let chosen = ChosenFolders::default();
        chosen.add("/work/api");
        assert!(chosen.contains("/work/api"));
        assert!(!chosen.contains("/work"));
        assert!(!chosen.contains("/work/api/src"));
        for index in 0..MAX_CHOSEN {
            chosen.add(format!("/work/{index}"));
        }
        assert!(!chosen.contains("/work/api"));
        assert!(chosen.contains("/work/0"));
    }
}
