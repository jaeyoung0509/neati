//! What filled the disk (#589).
//!
//! A complete scan that ran anyway leaves one small record per day: free space
//! and the measured size of each catalog location, by catalog id. Nothing here
//! starts a scan, reads a file name or keeps a path. A location that was not
//! measured in full is left out, so it can never become a growth claim.

mod record;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use crate::metrics::DiskMetricsCollector;
use crate::models::{DiskGrowth, ScanResult};
use crate::signatures::SignatureRegistry;
use neati_platform::{unix_timestamp, PlatformEnvironment};
use record::GrowthRecord;

/// Name of the record in the app's configuration directory.
pub const RECORD_FILE_NAME: &str = "disk-growth.json";
/// A record larger than this is not one neati wrote; it is ignored.
const MAX_RECORD_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// The record, and the only place that reads or writes its file.
///
/// Only the desktop app names a file. Without one nothing is kept, so the
/// command line and tests never write here.
#[derive(Default)]
pub struct GrowthLog {
    file: OnceLock<PathBuf>,
    /// Serializes read-modify-write within this process.
    writing: Mutex<()>,
}

impl GrowthLog {
    pub fn keep_in(&self, file: PathBuf) {
        let _ = self.file.set(file);
    }

    /// Adds a complete scan of every category to today's entry.
    pub fn record(
        &self,
        scan: &ScanResult,
        registry: &SignatureRegistry,
        environment: &PlatformEnvironment,
    ) {
        if self.file.get().is_none() || scan.cancelled {
            return;
        }
        match DiskMetricsCollector::get_primary_disk(environment) {
            Ok(disk) => self.add(
                record::measured_sizes(
                    scan.categories.iter().flat_map(|category| &category.items),
                    |id| registry.get(id).is_some(),
                ),
                disk.available_bytes,
                unix_timestamp(),
            ),
            Err(error) => crate::diagnostics::log_error(
                "disk-growth",
                &format!("Free space could not be read, so nothing was recorded: {error}"),
            ),
        }
    }

    fn add(&self, sizes: BTreeMap<String, u64>, free_bytes: u64, now: u64) {
        let Some(file) = self.file.get() else { return };
        let _writing = self
            .writing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut record = self.load();
        record.add(now, free_bytes, sizes);
        let written = serde_json::to_vec(&record)
            .map_err(|error| error.to_string())
            .and_then(|bytes| {
                neati_platform::file_ops::atomic_write(file, &bytes)
                    .map_err(|error| error.to_string())
            });
        if let Err(error) = written {
            crate::diagnostics::log_error(
                "disk-growth",
                &format!("The disk growth record could not be saved: {error}"),
            );
        }
    }

    /// The change over about a week, or `None` until two days are recorded.
    pub fn growth(&self, registry: &SignatureRegistry) -> Option<DiskGrowth> {
        self.load().growth(|id| {
            registry
                .get(id)
                .map(|signature| (signature.name.clone(), signature.description.clone()))
        })
    }

    /// The saved record; a missing, linked, oversized or corrupt file is empty.
    fn load(&self) -> GrowthRecord {
        let Some(file) = self.file.get() else {
            return GrowthRecord::default();
        };
        let readable = std::fs::symlink_metadata(file)
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() <= MAX_RECORD_FILE_BYTES);
        if !readable {
            return GrowthRecord::default();
        }
        std::fs::read(file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<GrowthRecord>(&bytes).ok())
            .map(GrowthRecord::sanitize)
            .unwrap_or_default()
    }
}
