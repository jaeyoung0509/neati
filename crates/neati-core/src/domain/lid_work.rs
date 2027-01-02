//! When this Mac works on with its lid closed (#640).
//!
//! A closed Mac runs out of sight, often in a bag, so every limit fails
//! closed: a battery, a heat or a network nobody can read never counts as
//! fine. Only the short gaps of ordinary work are waited out: a tunnel, or the
//! pause between two answers.

use super::HeatLevel;
use serde::{Deserialize, Serialize};

pub const BATTERY_PERCENT: std::ops::RangeInclusive<u8> = 10..=90;
pub const CHIP_CELSIUS: std::ops::RangeInclusive<u8> = 60..=100;

/// The internet may be away this long before the Mac sleeps.
pub const OFFLINE_GRACE_SECONDS: u64 = 5 * 60;
/// Work may pause this long: an agent between two steps is not finished.
pub const WORK_GRACE_SECONDS: u64 = 3 * 60;
/// A chip passes any limit for a moment when a build starts.
const HOT_SECONDS: u64 = 30;
/// After a stop, work starts again only clearly inside the limit, so a reading
/// on the edge does not switch back and forth.
const BATTERY_MARGIN: f32 = 3.0;
const CELSIUS_MARGIN: f32 = 8.0;

/// What the person chose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(default)]
pub struct LidWorkSettings {
    pub enabled: bool,
    /// On battery, the charge at which the Mac sleeps.
    pub min_battery_percent: u8,
    /// The chip temperature at which the Mac sleeps.
    pub max_chip_celsius: u8,
    pub needs_internet: bool,
    /// Whose work counts: names from [`AI_APPS`] and [`TERMINAL_AGENTS`].
    /// Empty means everyone's.
    pub apps: Vec<String>,
}

impl Default for LidWorkSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            min_battery_percent: 30,
            max_chip_celsius: 85,
            needs_internet: true,
            apps: Vec::new(),
        }
    }
}

impl LidWorkSettings {
    pub fn sanitize(mut self) -> Self {
        self.min_battery_percent = self
            .min_battery_percent
            .clamp(*BATTERY_PERCENT.start(), *BATTERY_PERCENT.end());
        self.max_chip_celsius = self
            .max_chip_celsius
            .clamp(*CHIP_CELSIUS.start(), *CHIP_CELSIUS.end());
        // In the order of the list, each once, and only what can be recognised.
        self.apps = AI_APPS
            .into_iter()
            .chain([TERMINAL_AGENTS])
            .filter(|name| self.apps.iter().any(|chosen| chosen == name))
            .map(str::to_owned)
            .collect();
        self
    }

    /// Whether the work of this app, or of [`TERMINAL_AGENTS`], counts.
    pub fn counts(&self, name: &str) -> bool {
        self.apps.is_empty() || self.apps.iter().any(|chosen| chosen == name)
    }
}

/// What the machine says at one moment. `None` is a reading that failed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LidWorkReading {
    /// Something works right now.
    pub works: bool,
    pub plugged_in: Option<bool>,
    pub battery_percent: Option<f32>,
    pub online: Option<bool>,
    pub heat: Option<HeatLevel>,
    pub chip_celsius: Option<f32>,
}

/// Why a closed Mac sleeps as usual.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LidWorkStop {
    NothingWorks,
    TooHot,
    /// Neither macOS nor a sensor says how warm the Mac is.
    HeatUnknown,
    LowBattery,
    BatteryUnknown,
    Offline,
}

/// Remembers what one reading cannot say: how long something has been so.
///
/// Times are seconds on a clock that keeps counting during sleep.
#[derive(Debug, Default)]
pub struct LidWorkJudge {
    last_worked: Option<u64>,
    last_online: Option<u64>,
    hot_since: Option<u64>,
    stopped: Option<LidWorkStop>,
}

impl LidWorkJudge {
    /// `Ok` while the Mac may work on with the lid closed.
    pub fn judge(
        &mut self,
        settings: &LidWorkSettings,
        reading: &LidWorkReading,
        now: u64,
    ) -> Result<(), LidWorkStop> {
        let verdict = self.verdict(settings, reading, now);
        self.stopped = verdict.err();
        verdict
    }

    fn verdict(
        &mut self,
        settings: &LidWorkSettings,
        reading: &LidWorkReading,
        now: u64,
    ) -> Result<(), LidWorkStop> {
        if reading.works {
            self.last_worked = Some(now);
        }
        if reading.online == Some(true) {
            self.last_online = Some(now);
        }
        if !within(self.last_worked, now, WORK_GRACE_SECONDS) {
            return Err(LidWorkStop::NothingWorks);
        }
        self.heat(settings, reading, now)?;
        self.battery(settings, reading)?;
        if settings.needs_internet && !within(self.last_online, now, OFFLINE_GRACE_SECONDS) {
            return Err(LidWorkStop::Offline);
        }
        Ok(())
    }

    fn heat(
        &mut self,
        settings: &LidWorkSettings,
        reading: &LidWorkReading,
        now: u64,
    ) -> Result<(), LidWorkStop> {
        // macOS slows the machine down by itself here; no setting overrules it.
        if matches!(reading.heat, Some(HeatLevel::Hot | HeatLevel::Critical)) {
            return Err(LidWorkStop::TooHot);
        }
        let Some(celsius) = reading.chip_celsius else {
            self.hot_since = None;
            // The chosen limit cannot be checked. What macOS says still can.
            return match reading.heat {
                Some(_) => Ok(()),
                None => Err(LidWorkStop::HeatUnknown),
            };
        };
        let limit = f32::from(settings.max_chip_celsius);
        if self.stopped == Some(LidWorkStop::TooHot) {
            return match celsius <= limit - CELSIUS_MARGIN {
                true => {
                    self.hot_since = None;
                    Ok(())
                }
                false => Err(LidWorkStop::TooHot),
            };
        }
        if celsius < limit {
            self.hot_since = None;
            return Ok(());
        }
        let since = *self.hot_since.get_or_insert(now);
        match now.saturating_sub(since) >= HOT_SECONDS {
            true => Err(LidWorkStop::TooHot),
            false => Ok(()),
        }
    }

    fn battery(
        &self,
        settings: &LidWorkSettings,
        reading: &LidWorkReading,
    ) -> Result<(), LidWorkStop> {
        if reading.plugged_in == Some(true) {
            return Ok(());
        }
        let Some(percent) = reading.battery_percent else {
            return Err(LidWorkStop::BatteryUnknown);
        };
        let margin = match self.stopped {
            Some(LidWorkStop::LowBattery) => BATTERY_MARGIN,
            _ => 0.0,
        };
        match percent > f32::from(settings.min_battery_percent) + margin {
            true => Ok(()),
            false => Err(LidWorkStop::LowBattery),
        }
    }
}

fn within(last: Option<u64>, now: u64, grace: u64) -> bool {
    last.is_some_and(|last| now.saturating_sub(last) < grace)
}

/// The AI apps whose work is recognised.
///
/// They ask macOS to stay awake while they work, which is the one thing every
/// one of them says in the same way.
pub const AI_APPS: [&str; 8] = [
    "Claude",
    "ChatGPT",
    "Codex",
    "Cursor",
    "Antigravity",
    "Gemini",
    "Windsurf",
    "Conductor",
];

/// Coding agents that work in a terminal, as one choice beside the apps.
pub const TERMINAL_AGENTS: &str = "terminal";

/// The AI app a program belongs to, when it is one.
pub fn ai_app_of(program: &str) -> Option<&'static str> {
    // The outermost bundle: a helper app inside belongs to the app around it.
    let bundle = program
        .split('/')
        .find_map(|part| part.strip_suffix(".app"))?;
    AI_APPS.into_iter().find(|app| *app == bundle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on() -> LidWorkSettings {
        LidWorkSettings {
            enabled: true,
            ..LidWorkSettings::default()
        }
    }

    fn fine() -> LidWorkReading {
        LidWorkReading {
            works: true,
            plugged_in: Some(false),
            battery_percent: Some(80.0),
            online: Some(true),
            heat: Some(HeatLevel::Normal),
            chip_celsius: Some(60.0),
        }
    }

    #[test]
    fn missing_fields_are_off_and_limits_stay_in_range() {
        let empty: LidWorkSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, LidWorkSettings::default());
        assert!(!empty.enabled);
        let wild = |value| {
            let settings = LidWorkSettings {
                min_battery_percent: value,
                max_chip_celsius: value,
                ..on()
            }
            .sanitize();
            (settings.min_battery_percent, settings.max_chip_celsius)
        };
        assert_eq!((wild(0), wild(255)), ((10, 60), (90, 100)));
    }

    #[test]
    fn everyone_counts_until_someone_is_chosen() {
        let chosen = |names: &[&str]| {
            LidWorkSettings {
                apps: names.iter().map(|name| (*name).to_owned()).collect(),
                ..on()
            }
            .sanitize()
        };
        assert!(chosen(&[]).counts("Claude") && chosen(&[]).counts(TERMINAL_AGENTS));
        let two = chosen(&["terminal", "Solitaire", "Claude", "Claude"]);
        assert_eq!(two.apps, ["Claude", "terminal"]);
        assert!(two.counts("Claude") && two.counts(TERMINAL_AGENTS) && !two.counts("ChatGPT"));
    }

    #[test]
    fn work_goes_on_through_a_short_pause_and_no_longer() {
        let mut judge = LidWorkJudge::default();
        let paused = LidWorkReading {
            works: false,
            ..fine()
        };
        assert_eq!(
            judge.judge(&on(), &paused, 0),
            Err(LidWorkStop::NothingWorks)
        );
        assert_eq!(judge.judge(&on(), &fine(), 10), Ok(()));
        assert_eq!(judge.judge(&on(), &paused, 9 + WORK_GRACE_SECONDS), Ok(()));
        assert_eq!(
            judge.judge(&on(), &paused, 10 + WORK_GRACE_SECONDS),
            Err(LidWorkStop::NothingWorks)
        );
    }

    #[test]
    fn a_tunnel_is_waited_out_but_only_after_there_was_internet() {
        let offline = LidWorkReading {
            online: Some(false),
            ..fine()
        };
        let unknown = LidWorkReading {
            online: None,
            ..fine()
        };
        let mut judge = LidWorkJudge::default();
        assert_eq!(judge.judge(&on(), &offline, 0), Err(LidWorkStop::Offline));
        assert_eq!(judge.judge(&on(), &unknown, 1), Err(LidWorkStop::Offline));
        assert_eq!(judge.judge(&on(), &fine(), 10), Ok(()));
        assert_eq!(
            judge.judge(&on(), &offline, 9 + OFFLINE_GRACE_SECONDS),
            Ok(())
        );
        assert_eq!(
            judge.judge(&on(), &offline, 10 + OFFLINE_GRACE_SECONDS),
            Err(LidWorkStop::Offline)
        );
        let offline_is_fine = LidWorkSettings {
            needs_internet: false,
            ..on()
        };
        assert_eq!(judge.judge(&offline_is_fine, &offline, 9_999), Ok(()));
    }

    #[test]
    fn the_battery_stops_at_the_limit_and_needs_a_margin_to_start_again() {
        let at = |percent| LidWorkReading {
            battery_percent: Some(percent),
            ..fine()
        };
        let mut judge = LidWorkJudge::default();
        assert_eq!(judge.judge(&on(), &at(31.0), 0), Ok(()));
        assert_eq!(
            judge.judge(&on(), &at(30.0), 5),
            Err(LidWorkStop::LowBattery)
        );
        assert_eq!(
            judge.judge(&on(), &at(32.0), 10),
            Err(LidWorkStop::LowBattery)
        );
        assert_eq!(judge.judge(&on(), &at(34.0), 15), Ok(()));
    }

    #[test]
    fn power_from_the_wall_needs_no_charge_and_unknown_power_needs_a_known_one() {
        let mut judge = LidWorkJudge::default();
        let empty = LidWorkReading {
            battery_percent: None,
            ..fine()
        };
        assert_eq!(
            judge.judge(&on(), &empty, 0),
            Err(LidWorkStop::BatteryUnknown)
        );
        let plugged = LidWorkReading {
            plugged_in: Some(true),
            ..empty
        };
        assert_eq!(judge.judge(&on(), &plugged, 1), Ok(()));
        let unsure = LidWorkReading {
            plugged_in: None,
            battery_percent: Some(10.0),
            ..fine()
        };
        assert_eq!(judge.judge(&on(), &unsure, 2), Err(LidWorkStop::LowBattery));
    }

    #[test]
    fn a_hot_chip_stops_after_a_while_and_cools_before_work_goes_on() {
        let at = |celsius| LidWorkReading {
            chip_celsius: Some(celsius),
            ..fine()
        };
        let mut judge = LidWorkJudge::default();
        assert_eq!(judge.judge(&on(), &at(92.0), 0), Ok(()));
        assert_eq!(judge.judge(&on(), &at(70.0), 20), Ok(()));
        assert_eq!(judge.judge(&on(), &at(92.0), 25), Ok(()));
        assert_eq!(judge.judge(&on(), &at(92.0), 54), Ok(()));
        assert_eq!(judge.judge(&on(), &at(92.0), 55), Err(LidWorkStop::TooHot));
        assert_eq!(judge.judge(&on(), &at(80.0), 60), Err(LidWorkStop::TooHot));
        assert_eq!(judge.judge(&on(), &at(77.0), 65), Ok(()));
        assert_eq!(judge.judge(&on(), &at(90.0), 70), Ok(()));
    }

    #[test]
    fn what_macos_calls_hot_stops_at_once_whatever_was_chosen() {
        let most = LidWorkSettings {
            max_chip_celsius: 100,
            ..on()
        };
        for level in [HeatLevel::Hot, HeatLevel::Critical] {
            let hot = LidWorkReading {
                heat: Some(level),
                chip_celsius: Some(50.0),
                ..fine()
            };
            assert_eq!(
                LidWorkJudge::default().judge(&most, &hot, 0),
                Err(LidWorkStop::TooHot)
            );
        }
    }

    #[test]
    fn heat_nobody_can_read_is_never_fine() {
        let blind = LidWorkReading {
            heat: None,
            chip_celsius: None,
            ..fine()
        };
        assert_eq!(
            LidWorkJudge::default().judge(&on(), &blind, 0),
            Err(LidWorkStop::HeatUnknown)
        );
        let verdict_only = LidWorkReading {
            chip_celsius: None,
            ..fine()
        };
        assert_eq!(
            LidWorkJudge::default().judge(&on(), &verdict_only, 0),
            Ok(())
        );
    }

    #[test]
    fn a_helper_belongs_to_the_app_around_it_and_a_lookalike_to_nobody() {
        for (program, app) in [
            (
                "/Applications/Claude.app/Contents/MacOS/Claude",
                Some("Claude"),
            ),
            (
                "/Applications/ChatGPT.app/Contents/Frameworks/Helper.app/Contents/MacOS/Helper",
                Some("ChatGPT"),
            ),
            ("/Applications/Claudette.app/Contents/MacOS/Claude", None),
            (
                "/Applications/Music.app/Contents/Claude.app/Contents/MacOS/x",
                None,
            ),
            ("/usr/bin/caffeinate", None),
        ] {
            assert_eq!(ai_app_of(program), app, "{program}");
        }
    }
}
