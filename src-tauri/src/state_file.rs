//! Small records neati keeps next to its settings.
//!
//! Each is disposable: losing one can repeat a notice, never lose a setting.
//! A missing, oversized, linked or unreadable file therefore reads as empty.

use std::path::Path;

use serde::de::DeserializeOwned;
use serde::Serialize;

/// A record larger than this is not one neati wrote; it is ignored.
pub const MAX_BYTES: u64 = 256 * 1024;

pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    // A link is not a file neati wrote, so it is not followed.
    let small = std::fs::symlink_metadata(path)
        .map(|metadata| metadata.is_file() && metadata.len() <= MAX_BYTES)
        .unwrap_or(false);
    if !small {
        return T::default();
    }
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Replaces the record atomically. A failure is logged under `source`: the
/// work it records already happened.
pub fn save<T: Serialize>(path: &Path, record: &T, source: &str) {
    let written = serde_json::to_vec_pretty(record)
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            neati_platform::file_ops::atomic_write(path, &bytes).map_err(|error| error.to_string())
        });
    if let Err(error) = written {
        crate::diagnostics::log_error(source, &format!("The record could not be saved: {error}"));
    }
}
