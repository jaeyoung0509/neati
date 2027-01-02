//! What the window shows about working with the lid closed (#640).
use crate::models::HeatLevel;
use serde::{Deserialize, Serialize};

pub use neati_core::domain::lid_work::{LidWorkReading, LidWorkSettings, LidWorkStop};

/// What works right now, and so keeps the Mac going.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", content = "name", rename_all = "snake_case")]
pub enum LidWorkSource {
    /// An AI app that asked macOS to stay awake.
    App(String),
    /// A coding agent in a terminal.
    Agent,
    /// A Keep awake session or rule.
    KeepAwake,
}

/// One time the lid was closed while this Mac worked on. Times are epoch
/// seconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct LidTrip {
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub closed_at: u64,
    /// Unset while the lid is still closed and the work goes on.
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub ended_at: Option<u64>,
    pub battery_at_start: Option<f32>,
    pub battery_at_end: Option<f32>,
    /// Why the Mac went to sleep; unset when the person opened it first.
    pub stop: Option<LidWorkStop>,
    /// macOS put the Mac to sleep although nothing allowed it.
    pub slept_anyway: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct LidWorkState {
    /// This Mac has a lid that neati can read.
    pub has_lid: bool,
    /// Closing the lid now would not stop the work.
    pub ready: bool,
    pub source: Option<LidWorkSource>,
    /// Why closing the lid would let this Mac sleep.
    pub stop: Option<LidWorkStop>,
    pub plugged_in: Option<bool>,
    pub battery_percent: Option<f32>,
    pub online: Option<bool>,
    pub heat: Option<HeatLevel>,
    pub chip_celsius: Option<f32>,
    pub last_trip: Option<LidTrip>,
    /// The AI apps on this Mac, to choose from. Only the window needs them, so
    /// the check in the background leaves this empty.
    pub ai_apps: Vec<String>,
    /// macOS refused to keep this Mac going.
    pub error: Option<String>,
}
