//! Disk alerts (#632): say when free space runs low, off by default.
use serde::{Deserialize, Serialize};

pub const MIN_DISK_ALERT_GB: u16 = 5;
pub const MAX_DISK_ALERT_GB: u16 = 500;
pub const DEFAULT_DISK_ALERT_GB: u16 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(default)]
pub struct DiskAlertSettings {
    pub enabled: bool,
    /// Free space under this many GB is worth saying.
    pub below_gb: u16,
}

impl Default for DiskAlertSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            below_gb: DEFAULT_DISK_ALERT_GB,
        }
    }
}

impl DiskAlertSettings {
    pub fn sanitize(mut self) -> Self {
        self.below_gb = self.below_gb.clamp(MIN_DISK_ALERT_GB, MAX_DISK_ALERT_GB);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_are_off_and_the_limit_stays_in_range() {
        let empty: DiskAlertSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, DiskAlertSettings::default());
        assert!(!empty.enabled);
        let limit = |below_gb| {
            DiskAlertSettings {
                enabled: true,
                below_gb,
            }
            .sanitize()
            .below_gb
        };
        assert_eq!((limit(0), limit(50), limit(u16::MAX)), (5, 50, 500));
    }
}
