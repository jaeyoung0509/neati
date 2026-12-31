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

/// `time` in whole seconds since the Unix epoch; `None` before 1970.
pub fn unix_seconds(time: SystemTime) -> Option<u64> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .map(|elapsed| elapsed.as_secs())
}

/// When an entry was last modified, in seconds since the Unix epoch.
pub fn modified_seconds(metadata: &std::fs::Metadata) -> Option<u64> {
    metadata.modified().ok().and_then(unix_seconds)
}

/// Time on a clock that never goes back and keeps counting while the machine
/// sleeps.
///
/// `Instant` stops during sleep on macOS, and the wall clock can be set by a
/// person. A limit that must hold across both, such as the end of a file
/// share, is measured here. Only differences between two readings mean
/// anything.
pub fn continuous_now() -> std::time::Duration {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        #[cfg(target_os = "macos")]
        const CLOCK: libc::clockid_t = libc::CLOCK_MONOTONIC;
        #[cfg(target_os = "linux")]
        const CLOCK: libc::clockid_t = libc::CLOCK_BOOTTIME;
        let mut time = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `time` is a valid timespec for the call to fill, and both
        // clocks exist on every supported version of their platform.
        let status = unsafe { libc::clock_gettime(CLOCK, &mut time) };
        assert_eq!(status, 0, "the monotonic clock is always readable");
        std::time::Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed()
    }
}

#[cfg(test)]
mod tests {
    use super::{continuous_now, unix_timestamp};
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn the_timestamp_is_the_current_wall_clock_in_whole_seconds() {
        let before = UNIX_EPOCH.elapsed().unwrap();
        let now = Duration::from_secs(unix_timestamp());
        let after = UNIX_EPOCH.elapsed().unwrap();

        assert!(now + Duration::from_secs(1) > before);
        assert!(now <= after);
    }

    #[test]
    fn the_continuous_clock_moves_forward_at_the_usual_pace() {
        let before = continuous_now();
        std::thread::sleep(Duration::from_millis(20));
        let passed = continuous_now() - before;
        assert!(passed >= Duration::from_millis(20), "{passed:?}");
        assert!(passed < Duration::from_secs(20), "{passed:?}");
    }
}
