//! The wall clock, as neati's records and validity windows use it.

use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds since the Unix epoch, for comparing against backend validity
/// windows. A clock before 1970 reads as zero instead of failing.
pub fn unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::unix_timestamp;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn the_timestamp_is_the_current_wall_clock_in_whole_seconds() {
        let before = UNIX_EPOCH.elapsed().unwrap();
        let now = Duration::from_secs(unix_timestamp());
        let after = UNIX_EPOCH.elapsed().unwrap();

        assert!(now + Duration::from_secs(1) > before);
        assert!(now <= after);
    }
}
