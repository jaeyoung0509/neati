//! Disk alerts (#632): says when the disk is nearly full.
//!
//! A driving adapter on a timer, like usage alerts. A check reads the free
//! space of the system volume and what the last scan already found; it never
//! starts a scan and removes nothing. Off by default
//! (`NeatiSettings.disk_alerts`). Only the desktop app checks.

pub mod decide;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::models::NeatiSettings;
use crate::services::SettingsAuthority;
use decide::{DiskAlert, DiskAlertState};

/// Name of the state file in the app's configuration directory.
pub const STATE_FILE_NAME: &str = "disk-alerts.json";
/// While alerts are off, a check reads the setting and does nothing else.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(10 * 60);
/// The first check waits until launch work has settled.
pub const FIRST_CHECK_DELAY: Duration = Duration::from_secs(60);

const BYTES_PER_GB: u64 = 1024 * 1024 * 1024;

/// What a check may read. Implementations must not scan.
pub trait DiskReading: Send + Sync {
    fn free_bytes(&self) -> Option<u64>;
    /// What Clean would remove, as the last scan measured it.
    fn ready_bytes(&self, settings: &NeatiSettings) -> Option<u64>;
}

/// The system volume and the scan neati already holds.
pub struct NativeDiskReading {
    environment: Arc<neati_platform::PlatformEnvironment>,
    cleanup: Arc<crate::services::CleanupService>,
}

impl NativeDiskReading {
    pub fn new(
        environment: Arc<neati_platform::PlatformEnvironment>,
        cleanup: Arc<crate::services::CleanupService>,
    ) -> Self {
        Self {
            environment,
            cleanup,
        }
    }
}

impl DiskReading for NativeDiskReading {
    fn free_bytes(&self) -> Option<u64> {
        crate::metrics::DiskMetricsCollector::get_primary_disk(&self.environment)
            .ok()
            .map(|disk| disk.available_bytes)
    }

    fn ready_bytes(&self, settings: &NeatiSettings) -> Option<u64> {
        self.cleanup.ready_bytes(settings)
    }
}

/// Where the person hears an alert.
pub trait Notifier: Send + Sync {
    fn notify(&self, title: &str, body: &str);
}

pub struct DiskAlerts {
    disk: Arc<dyn DiskReading>,
    settings: Arc<SettingsAuthority>,
    notifier: Arc<dyn Notifier>,
    state_file: Option<PathBuf>,
    state: Mutex<DiskAlertState>,
}

impl DiskAlerts {
    pub fn new(
        disk: Arc<dyn DiskReading>,
        settings: Arc<SettingsAuthority>,
        notifier: Arc<dyn Notifier>,
        state_file: Option<PathBuf>,
    ) -> Self {
        let state = state_file
            .as_deref()
            .map(crate::state_file::load)
            .unwrap_or_default();
        Self {
            disk,
            settings,
            notifier,
            state_file,
            state: Mutex::new(state),
        }
    }

    /// One check. An unknown reading is not a full disk, so it says nothing.
    pub fn tick(&self) -> Option<DiskAlert> {
        let settings = self.settings.snapshot().ok()?;
        if !settings.disk_alerts.enabled {
            return None;
        }
        let free = self.disk.free_bytes()?;
        let limit = u64::from(settings.disk_alerts.below_gb) * BYTES_PER_GB;
        // What is ready is only read when there is something to say.
        let ready = (free < limit)
            .then(|| self.disk.ready_bytes(&settings))
            .flatten();
        let alert = {
            // The state is a disposable record: a poisoned lock is recovered.
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let (alert, next) = decide::check(free, limit, ready, *state);
            if next != *state {
                *state = next;
                if let Some(path) = &self.state_file {
                    crate::state_file::save(path, &next, "disk-alerts");
                }
            }
            alert
        }?;
        self.notifier.notify(&alert.title, &alert.body);
        Some(alert)
    }
}

/// Starts the app's periodic check.
pub fn spawn(alerts: Arc<DiskAlerts>) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK_DELAY).await;
        loop {
            let check = alerts.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || check.tick()).await;
            tokio::time::sleep(CHECK_INTERVAL).await;
        }
    });
}

#[cfg(test)]
mod tests;
