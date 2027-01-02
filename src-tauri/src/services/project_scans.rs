//! The project scans a removal may still be planned from.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use crate::developer_artifacts::DeveloperArtifactInventory;

/// Scans kept at a time. A look at one folder must not take away the list
/// another window is about to clean.
const MOST_SCANS: usize = 3;

/// The latest project scans, newest first.
#[derive(Default)]
pub(super) struct ProjectScans(Mutex<Vec<DeveloperArtifactInventory>>);

impl ProjectScans {
    fn locked(&self) -> MutexGuard<'_, Vec<DeveloperArtifactInventory>> {
        // A scan is a disposable reading.
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn publish(&self, inventory: DeveloperArtifactInventory) {
        let mut scans = self.locked();
        scans.retain(DeveloperArtifactInventory::is_fresh);
        scans.truncate(MOST_SCANS - 1);
        scans.insert(0, inventory);
    }

    /// The newest scan that `is_wanted`, while it is fresh enough to act on.
    pub(super) fn find(
        &self,
        is_wanted: impl Fn(&DeveloperArtifactInventory) -> bool,
    ) -> Option<DeveloperArtifactInventory> {
        self.locked()
            .iter()
            .find(|inventory| inventory.is_fresh() && is_wanted(inventory))
            .cloned()
    }

    /// Drops what a removal took away from every scan that listed it.
    pub(super) fn forget(&self, removed: &[PathBuf]) {
        for inventory in self.locked().iter_mut() {
            inventory
                .records
                .retain(|_, record| !removed.iter().any(|gone| record.path.starts_with(gone)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use neati_platform::unix_timestamp;
    use std::collections::HashMap;

    fn scan(id: &str, created_at: u64) -> DeveloperArtifactInventory {
        DeveloperArtifactInventory {
            scan_id: id.into(),
            records: HashMap::new(),
            workspace_ids: Vec::new(),
            created_at,
            discovered_count: 0,
            measured_count: 0,
            skipped_entries: 0,
            cancelled: false,
            truncated: false,
            uninspected: Vec::new(),
            rules: Default::default(),
        }
    }

    fn holds(scans: &ProjectScans, id: &str) -> bool {
        scans.find(|scan| scan.scan_id == id).is_some()
    }

    #[test]
    fn only_the_latest_scans_are_kept() {
        let scans = ProjectScans::default();
        let now = unix_timestamp();
        for id in ["a", "b", "c"] {
            scans.publish(scan(id, now));
        }
        assert!(["a", "b", "c"].iter().all(|id| holds(&scans, id)));
        assert_eq!(scans.find(|_| true).unwrap().scan_id, "c", "newest first");
        scans.publish(scan("d", now));
        assert!(!holds(&scans, "a") && holds(&scans, "b"));
    }

    #[test]
    fn a_scan_that_is_too_old_is_not_acted_on() {
        let scans = ProjectScans::default();
        scans.publish(scan("old", 0));
        assert!(!holds(&scans, "old"));
        // It also gives its place to one that still counts.
        for id in ["a", "b", "c"] {
            scans.publish(scan(id, unix_timestamp()));
        }
        assert!(holds(&scans, "a"));
    }
}
