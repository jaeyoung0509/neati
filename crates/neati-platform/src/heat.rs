//! How much heat holds this machine back, as the system itself reports it.
//!
//! macOS publishes its thermal pressure level as a notification state, named in
//! `libkern/OSThermalNotification.h`. Reading it takes no permission and no
//! subprocess. Other platforms report `None`: unknown is never "not hot".

use neati_core::domain::heat::HeatLevel;

/// The system's current verdict, when it states one.
pub fn heat_level() -> Option<HeatLevel> {
    platform::pressure_level().and_then(level_from_pressure)
}

/// `OSThermalPressureLevel` on macOS. `Sleeping` stops the machine, so it is
/// the last level; a number the header does not name stays unknown.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn level_from_pressure(level: u64) -> Option<HeatLevel> {
    match level {
        0 => Some(HeatLevel::Normal),
        1 => Some(HeatLevel::Warm),
        2 => Some(HeatLevel::Hot),
        3 | 4 => Some(HeatLevel::Critical),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::{c_char, c_int};
    use std::sync::OnceLock;

    /// The value of `kOSThermalNotificationPressureLevelName`.
    const PRESSURE_LEVEL_NAME: &std::ffi::CStr = c"com.apple.system.thermalpressurelevel";
    const NOTIFY_STATUS_OK: u32 = 0;

    extern "C" {
        fn notify_register_check(name: *const c_char, out_token: *mut c_int) -> u32;
        fn notify_get_state(token: c_int, state: *mut u64) -> u32;
    }

    /// One registration for the life of the process, so a reading is one call.
    fn token() -> Option<c_int> {
        static TOKEN: OnceLock<Option<c_int>> = OnceLock::new();
        *TOKEN.get_or_init(|| {
            let mut token = 0;
            // SAFETY: the name is a NUL-ended constant and the token is a valid
            // place to write one integer; neither is kept after the call.
            let status = unsafe { notify_register_check(PRESSURE_LEVEL_NAME.as_ptr(), &mut token) };
            (status == NOTIFY_STATUS_OK).then_some(token)
        })
    }

    pub fn pressure_level() -> Option<u64> {
        let token = token()?;
        let mut state = 0;
        // SAFETY: the token came from a successful registration and is never
        // cancelled; the state is a valid place to write one integer.
        let status = unsafe { notify_get_state(token, &mut state) };
        (status == NOTIFY_STATUS_OK).then_some(state)
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    pub fn pressure_level() -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_level_the_system_names_has_one_meaning_and_no_other_does() {
        assert_eq!(level_from_pressure(0), Some(HeatLevel::Normal));
        assert_eq!(level_from_pressure(1), Some(HeatLevel::Warm));
        assert_eq!(level_from_pressure(2), Some(HeatLevel::Hot));
        assert_eq!(level_from_pressure(3), Some(HeatLevel::Critical));
        assert_eq!(level_from_pressure(4), Some(HeatLevel::Critical));
        // iOS counts in tens; those numbers mean nothing here.
        assert_eq!(level_from_pressure(20), None);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn macos_states_its_verdict() {
        assert!(heat_level().is_some());
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn other_platforms_do_not_claim_one() {
        assert_eq!(heat_level(), None);
    }
}
