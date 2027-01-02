//! The machine behind [`super::LidWork`].

use std::path::PathBuf;
use std::sync::Arc;

use neati_core::domain::lid_work::{ai_app_of, AI_APPS, TERMINAL_AGENTS};
use neati_platform::PlatformEnvironment;

use super::{LidHold, LidSleep, LidWorkSenses};
use crate::metrics::HeatSampler;
use crate::models::{HeatReading, LidWorkSettings, LidWorkSource, PowerSourceType};
use crate::power::{BatteryProvider, KeepAwakeManager};

pub struct NativeLidWorkSenses {
    environment: Arc<PlatformEnvironment>,
    awake: Arc<KeepAwakeManager>,
    battery: Arc<dyn BatteryProvider>,
    heat: Arc<HeatSampler>,
}

impl NativeLidWorkSenses {
    pub fn new(
        environment: Arc<PlatformEnvironment>,
        awake: Arc<KeepAwakeManager>,
        battery: Arc<dyn BatteryProvider>,
        heat: Arc<HeatSampler>,
    ) -> Self {
        Self {
            environment,
            awake,
            battery,
            heat,
        }
    }
}

impl LidWorkSenses for NativeLidWorkSenses {
    fn lid_closed(&self) -> Option<bool> {
        neati_platform::lid::lid_is_closed()
    }

    /// The cheap questions come first: reading the process list is the last
    /// one, and only when nothing else answered.
    fn source(&self, chosen: &LidWorkSettings) -> Option<LidWorkSource> {
        if let Some(app) = neati_platform::lid::programs_holding_sleep()
            .iter()
            .filter_map(|program| ai_app_of(program))
            .find(|app| chosen.counts(app))
        {
            return Some(LidWorkSource::App(app.to_owned()));
        }
        // A timer, or an app the person picked for Keep awake, is their own word.
        if self.awake.is_active() {
            return Some(LidWorkSource::KeepAwake);
        }
        (chosen.counts(TERMINAL_AGENTS)
            && crate::agent_activity::has_active_verified_session(&self.environment))
        .then_some(LidWorkSource::Agent)
    }

    fn power(&self) -> (Option<bool>, Option<f32>) {
        let reading = self.battery.read();
        let plugged_in = match reading.power_source {
            PowerSourceType::Ac => Some(true),
            PowerSourceType::Battery => Some(false),
            PowerSourceType::Unknown => None,
        };
        (plugged_in, reading.percent)
    }

    fn online(&self) -> Option<bool> {
        neati_platform::lid::has_internet_route()
    }

    fn heat(&self) -> HeatReading {
        self.heat.observe()
    }

    fn ai_apps(&self) -> Vec<String> {
        installed_ai_apps(&self.environment)
    }
}

pub(super) fn installed_ai_apps(environment: &PlatformEnvironment) -> Vec<String> {
    let folders = crate::power::open_apps::application_folders(environment);
    AI_APPS
        .into_iter()
        .filter(|app| {
            folders
                .iter()
                .any(|folder| folder.join(format!("{app}.app")).is_dir())
        })
        .map(str::to_owned)
        .collect()
}

/// Lid sleep is held by a guard process; `program` is neati's own executable.
pub struct NativeLidSleep {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    program: Option<PathBuf>,
}

impl NativeLidSleep {
    pub fn new(program: Option<PathBuf>) -> Self {
        Self { program }
    }
}

#[cfg(target_os = "macos")]
struct NativeHold {
    lid: neati_platform::lid_hold::LidSleepHold,
    /// A closed Mac nobody touches is idle, and idle sleep is a second switch.
    _idle: crate::power::PowerAssertion,
}

#[cfg(target_os = "macos")]
impl LidHold for NativeHold {
    fn renew(&mut self) -> Result<(), String> {
        self.lid.renew()
    }
}

impl LidSleep for NativeLidSleep {
    #[cfg(target_os = "macos")]
    fn hold(&self) -> Result<Box<dyn LidHold>, String> {
        let program = self
            .program
            .as_deref()
            .ok_or("neati could not find its own program.")?;
        let idle = crate::power::PowerAssertion::acquire(
            crate::models::AwakeBehavior::PreventSystemSleep,
            "neati keeps work going with the lid closed",
        )
        .map_err(|error| error.to_string())?;
        Ok(Box::new(NativeHold {
            lid: neati_platform::lid_hold::LidSleepHold::start(program)?,
            _idle: idle,
        }))
    }

    #[cfg(not(target_os = "macos"))]
    fn hold(&self) -> Result<Box<dyn LidHold>, String> {
        Err("This system decides itself what a closed lid does.".to_owned())
    }

    fn release_left_over(&self) {
        #[cfg(target_os = "macos")]
        if let Err(error) = neati_platform::lid_hold::let_lid_sleep() {
            crate::diagnostics::log_error("lid-work", &error);
        }
    }
}

/// Runs this process as the guard when it was started as one.
pub fn run_guard(args: &[String]) -> Option<i32> {
    #[cfg(target_os = "macos")]
    if args.first().map(String::as_str) == Some(neati_platform::lid_hold::GUARD_ARGUMENT) {
        return Some(neati_platform::lid_hold::run_guard());
    }
    #[cfg(not(target_os = "macos"))]
    let _ = args;
    None
}
