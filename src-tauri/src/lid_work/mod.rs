//! Working with the lid closed (#640).
//!
//! macOS decides what happens in the moment the lid closes, so this Mac is
//! made ready before: while there is work and every limit allows it. A check
//! looks at the machine every few seconds, asks the pure rules in
//! `neati_core::domain::lid_work`, and takes or lets go of one hold. Off by
//! default, and then nothing runs.

pub mod native;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use neati_core::domain::lid_work::LidWorkJudge;

use crate::models::{
    HeatReading, LidTrip, LidWorkReading, LidWorkSettings, LidWorkSource, LidWorkState,
};
use crate::services::SettingsAuthority;

/// How often the machine is looked at while the setting is on.
const CHECK_INTERVAL: Duration = Duration::from_secs(5);
/// A longer silence between two checks means that the Mac was asleep.
const ASLEEP_SECONDS: u64 = 60;

/// What a check asks the machine. `None` is a reading that failed.
pub trait LidWorkSenses: Send + Sync {
    fn lid_closed(&self) -> Option<bool>;
    /// What works right now, of the apps the person lets count.
    fn source(&self, chosen: &LidWorkSettings) -> Option<LidWorkSource>;
    /// Whether it is plugged in, and the charge in percent.
    fn power(&self) -> (Option<bool>, Option<f32>);
    fn online(&self) -> Option<bool>;
    fn heat(&self) -> HeatReading;
    /// The AI apps that are on this Mac, by the names the rules know.
    fn ai_apps(&self) -> Vec<String>;
}

/// Keeps the Mac going with a closed lid. Dropping it lets the Mac sleep.
pub trait LidHold: Send {
    /// Says that neati still wants it. A hold nobody renews lets go by itself.
    fn renew(&mut self) -> Result<(), String>;
}

pub trait LidSleep: Send + Sync {
    fn hold(&self) -> Result<Box<dyn LidHold>, String>;
    /// Puts back what a neati that was ended by force may have left.
    fn release_left_over(&self);
}

#[derive(Default)]
struct Run {
    judge: LidWorkJudge,
    hold: Option<Box<dyn LidHold>>,
    state: LidWorkState,
    last_check: Option<Now>,
    /// It slept with the lid closed. Nothing starts again before the lid
    /// opens, or a short wake in a bag would turn into a long one.
    slept_closed: bool,
}

pub struct LidWork {
    senses: Box<dyn LidWorkSenses>,
    sleep: Box<dyn LidSleep>,
    settings: Arc<SettingsAuthority>,
    run: Mutex<Run>,
    /// Whether the last check left a hold, for the loop that must not wait.
    holds: AtomicBool,
    /// What the last check said, for a window that must not wait for the next.
    ready: AtomicBool,
    wake: tokio::sync::Notify,
}

/// Seconds now, on the clock that counts through sleep and on the wall.
#[derive(Clone, Copy)]
struct Now {
    steady: u64,
    wall: u64,
}

impl Now {
    fn read() -> Self {
        Self {
            steady: neati_platform::continuous_now().as_secs(),
            wall: neati_platform::unix_timestamp(),
        }
    }
}

impl LidWork {
    pub fn new(
        senses: Box<dyn LidWorkSenses>,
        sleep: Box<dyn LidSleep>,
        settings: Arc<SettingsAuthority>,
    ) -> Self {
        Self {
            senses,
            sleep,
            settings,
            run: Mutex::new(Run::default()),
            holds: AtomicBool::new(false),
            ready: AtomicBool::new(false),
            wake: tokio::sync::Notify::new(),
        }
    }

    /// Looks at the machine now and says what that means. The window asks this
    /// while its page is open, also with the setting off, to show the readings
    /// beside the limits.
    pub fn look(&self) -> LidWorkState {
        let mut state = self.check(Now::read());
        self.wake.notify_one();
        if state.has_lid {
            state.ai_apps = self.senses.ai_apps();
        }
        state
    }

    /// Whether the lid can be closed, without looking again. Not while the work
    /// or the internet pauses: this Mac still goes on then, but may sleep soon.
    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::Relaxed)
    }

    /// Whether the next check has something to do. Switched off while it holds
    /// this Mac, one more lets go, also when no window asks for it.
    fn has_work(&self) -> bool {
        self.limits().enabled || self.holds.load(Ordering::Relaxed)
    }

    /// Lets the Mac sleep again, when neati ends.
    pub fn shut_down(&self) {
        self.run().hold = None;
    }

    fn run(&self) -> MutexGuard<'_, Run> {
        // Every field is replaced whole, and a hold lost in a panic lets go.
        self.run
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn limits(&self) -> LidWorkSettings {
        self.settings
            .snapshot()
            .map(|settings| settings.lid_work)
            .unwrap_or_default()
    }

    fn check(&self, now: Now) -> LidWorkState {
        let limits = self.limits();
        // One check at a time: two would judge the same moment twice.
        let mut run = self.run();
        let Some(lid_closed) = self.senses.lid_closed() else {
            *run = Run::default();
            self.holds.store(false, Ordering::Relaxed);
            self.ready.store(false, Ordering::Relaxed);
            return run.state.clone();
        };
        let slept_since = run
            .last_check
            .replace(now)
            .filter(|last| now.steady.saturating_sub(last.steady) > ASLEEP_SECONDS)
            .map(|last| last.wall);
        if !limits.enabled {
            // Without a check every few seconds a gap says nothing.
            run.last_check = None;
        }
        run.slept_closed = lid_closed && (run.slept_closed || slept_since.is_some());
        let source = self.senses.source(&limits);
        let (plugged_in, battery_percent) = self.senses.power();
        let heat = self.senses.heat();
        let reading = LidWorkReading {
            works: source.is_some(),
            plugged_in,
            battery_percent,
            online: self.senses.online(),
            heat: heat.level,
            chip_celsius: heat.chip_celsius,
        };
        let verdict = run.judge.judge(&limits, &reading, now.steady);
        let error = match limits.enabled && verdict.is_ok() && !run.slept_closed {
            true => self.keep_hold(&mut run.hold).err(),
            false => {
                run.hold = None;
                None
            }
        };
        let ready = run.hold.is_some();
        let pauses = !reading.works || (limits.needs_internet && reading.online != Some(true));
        self.holds.store(ready, Ordering::Relaxed);
        self.ready.store(ready && !pauses, Ordering::Relaxed);
        let stop = verdict.err();
        let last_trip = follow_trip(
            run.state.last_trip.take(),
            TripMoment {
                lid_closed,
                ready,
                stop,
                battery: battery_percent,
                now: now.wall,
                slept_since,
            },
        );
        run.state = LidWorkState {
            has_lid: true,
            ready,
            source,
            stop,
            plugged_in,
            battery_percent,
            online: reading.online,
            heat: heat.level,
            chip_celsius: heat.chip_celsius,
            last_trip,
            ai_apps: Vec::new(),
            error,
        };
        run.state.clone()
    }

    fn keep_hold(&self, hold: &mut Option<Box<dyn LidHold>>) -> Result<(), String> {
        if let Some(held) = hold {
            if held.renew().is_ok() {
                return Ok(());
            }
            // Whoever held it is gone, and it let go on the way.
            *hold = None;
        }
        *hold = Some(self.sleep.hold()?);
        Ok(())
    }
}

struct TripMoment {
    lid_closed: bool,
    ready: bool,
    stop: Option<crate::models::LidWorkStop>,
    battery: Option<f32>,
    now: u64,
    /// The last moment before a silence in which the Mac was asleep.
    slept_since: Option<u64>,
}

/// A trip starts when the lid closes on a ready Mac, and ends when it opens or
/// when a limit lets the Mac sleep, whichever comes first.
fn follow_trip(last: Option<LidTrip>, moment: TripMoment) -> Option<LidTrip> {
    let open = last.as_ref().is_some_and(|trip| trip.ended_at.is_none());
    if let (true, Some(slept_since)) = (open, moment.slept_since) {
        // The charge before the sleep is not known any more.
        return last.map(|trip| LidTrip {
            ended_at: Some(slept_since),
            slept_anyway: true,
            ..trip
        });
    }
    if open && !(moment.lid_closed && moment.ready) {
        return last.map(|trip| LidTrip {
            ended_at: Some(moment.now),
            battery_at_end: moment.battery,
            stop: moment.stop.filter(|_| moment.lid_closed),
            ..trip
        });
    }
    if !open && moment.lid_closed && moment.ready {
        return Some(LidTrip {
            closed_at: moment.now,
            ended_at: None,
            battery_at_start: moment.battery,
            battery_at_end: None,
            stop: None,
            slept_anyway: false,
        });
    }
    last
}

/// Starts the app's check. With the setting off it waits without a timer.
pub fn spawn(work: Arc<LidWork>) {
    tauri::async_runtime::spawn(async move {
        // Only with the setting on: the switch may be another app's.
        if work.limits().enabled {
            work.sleep.release_left_over();
        }
        loop {
            if work.has_work() {
                let check = work.clone();
                let _ =
                    tauri::async_runtime::spawn_blocking(move || check.check(Now::read())).await;
                tokio::time::sleep(CHECK_INTERVAL).await;
            } else {
                work.wake.notified().await;
            }
        }
    });
}

#[cfg(test)]
mod tests;
