use super::*;
use crate::models::{HeatLevel, LidWorkStop, NeatiSettings};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone)]
struct Machine {
    lid_closed: Option<bool>,
    source: Option<LidWorkSource>,
    percent: f32,
    online: bool,
    chip_celsius: f32,
}

impl Default for Machine {
    fn default() -> Self {
        Self {
            lid_closed: Some(false),
            source: Some(LidWorkSource::App("Claude".to_owned())),
            percent: 80.0,
            online: true,
            chip_celsius: 50.0,
        }
    }
}

impl LidWorkSenses for Arc<Mutex<Machine>> {
    fn lid_closed(&self) -> Option<bool> {
        self.lock().unwrap().lid_closed
    }
    fn source(&self, chosen: &LidWorkSettings) -> Option<LidWorkSource> {
        self.lock()
            .unwrap()
            .source
            .clone()
            .filter(|source| match source {
                LidWorkSource::App(name) => chosen.counts(name),
                _ => true,
            })
    }
    fn power(&self) -> (Option<bool>, Option<f32>) {
        (Some(false), Some(self.lock().unwrap().percent))
    }
    fn online(&self) -> Option<bool> {
        Some(self.lock().unwrap().online)
    }
    fn heat(&self) -> HeatReading {
        HeatReading {
            level: Some(HeatLevel::Normal),
            chip_celsius: Some(self.lock().unwrap().chip_celsius),
        }
    }
    fn ai_apps(&self) -> Vec<String> {
        vec!["Claude".to_owned()]
    }
}

#[derive(Default)]
struct Switch {
    held: AtomicUsize,
    starts: AtomicUsize,
    refuses: std::sync::atomic::AtomicBool,
    guard_gone: std::sync::atomic::AtomicBool,
}

struct FakeHold(Arc<Switch>);

impl LidHold for FakeHold {
    fn renew(&mut self) -> Result<(), String> {
        match self.0.guard_gone.swap(false, Ordering::SeqCst) {
            true => Err("gone".to_owned()),
            false => Ok(()),
        }
    }
}

impl Drop for FakeHold {
    fn drop(&mut self) {
        self.0.held.fetch_sub(1, Ordering::SeqCst);
    }
}

impl LidSleep for Arc<Switch> {
    fn hold(&self) -> Result<Box<dyn LidHold>, String> {
        if self.refuses.load(Ordering::SeqCst) {
            return Err("macOS refused".to_owned());
        }
        self.held.fetch_add(1, Ordering::SeqCst);
        self.starts.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(FakeHold(self.clone())))
    }
    fn release_left_over(&self) {}
}

struct Scene {
    work: LidWork,
    machine: Arc<Mutex<Machine>>,
    switch: Arc<Switch>,
    settings: Arc<SettingsAuthority>,
}

fn saved(enabled: bool) -> NeatiSettings {
    NeatiSettings {
        lid_work: LidWorkSettings {
            enabled,
            ..LidWorkSettings::default()
        },
        ..NeatiSettings::default()
    }
}

fn scene(enabled: bool) -> Scene {
    let machine = Arc::new(Mutex::new(Machine::default()));
    let switch = Arc::new(Switch::default());
    let settings = Arc::new(SettingsAuthority::new(saved(enabled)));
    Scene {
        work: LidWork::new(
            Box::new(machine.clone()),
            Box::new(switch.clone()),
            settings.clone(),
        ),
        machine,
        switch,
        settings,
    }
}

impl Scene {
    fn at(&self, second: u64) -> LidWorkState {
        self.work.check(Now {
            steady: second,
            wall: 1_000_000 + second,
        })
    }
    fn change(&self, change: impl FnOnce(&mut Machine)) {
        change(&mut self.machine.lock().unwrap());
    }
    fn held(&self) -> usize {
        self.switch.held.load(Ordering::SeqCst)
    }
}

#[test]
fn it_is_ready_before_the_lid_closes_and_only_when_turned_on() {
    let off = scene(false);
    let state = off.at(0);
    assert!(!state.ready && state.has_lid);
    assert_eq!(state.battery_percent, Some(80.0), "readings show while off");
    assert_eq!(off.held(), 0);

    let on = scene(true);
    assert!(on.at(0).ready);
    assert!(on.at(5).ready);
    assert_eq!(on.switch.starts.load(Ordering::SeqCst), 1, "one hold, kept");
    on.work.shut_down();
    assert_eq!(on.held(), 0);
}

#[test]
fn a_mac_without_a_lid_never_holds() {
    let scene = scene(true);
    scene.change(|machine| machine.lid_closed = None);
    assert_eq!(scene.at(0), LidWorkState::default());
    assert_eq!(scene.held(), 0);
}

#[test]
fn a_trip_ends_at_the_limit_and_says_why() {
    let scene = scene(true);
    scene.at(0);
    scene.change(|machine| machine.lid_closed = Some(true));
    let trip = scene.at(5).last_trip.expect("a trip");
    assert_eq!((trip.closed_at, trip.ended_at), (1_000_005, None));

    scene.change(|machine| machine.percent = 30.0);
    let state = scene.at(10);
    assert!(!state.ready);
    assert_eq!(scene.held(), 0, "the Mac may sleep now");
    let trip = state.last_trip.expect("a trip");
    assert_eq!(trip.stop, Some(LidWorkStop::LowBattery));
    assert_eq!(trip.ended_at, Some(1_000_010));
    assert_eq!(
        (trip.battery_at_start, trip.battery_at_end),
        (Some(80.0), Some(30.0))
    );
    assert!(!trip.slept_anyway);
}

#[test]
fn opening_the_lid_ends_a_trip_without_a_reason() {
    let scene = scene(true);
    scene.change(|machine| machine.lid_closed = Some(true));
    scene.at(0);
    scene.change(|machine| machine.lid_closed = Some(false));
    let state = scene.at(50);
    assert!(state.ready, "it stays ready for the next time");
    let trip = state.last_trip.expect("a trip");
    assert_eq!((trip.stop, trip.ended_at), (None, Some(1_000_050)));
}

#[test]
fn after_a_sleep_nothing_starts_before_the_lid_opens() {
    let scene = scene(true);
    scene.change(|machine| machine.lid_closed = Some(true));
    scene.at(0);
    // Nothing for ten minutes: macOS put it to sleep although neati held.
    let state = scene.at(600);
    assert!(!state.ready);
    assert_eq!(scene.held(), 0);
    let trip = state.last_trip.expect("a trip");
    assert!(trip.slept_anyway);
    assert_eq!(trip.ended_at, Some(1_000_000), "the last moment it worked");
    assert!(!scene.at(605).ready, "a short wake in a bag stays short");

    scene.change(|machine| machine.lid_closed = Some(false));
    assert!(scene.at(610).ready);
}

#[test]
fn a_lost_guard_is_started_again_and_a_refusal_is_said() {
    let scene = scene(true);
    scene.at(0);
    scene.switch.guard_gone.store(true, Ordering::SeqCst);
    assert!(scene.at(5).ready);
    assert_eq!(scene.held(), 1);
    assert_eq!(scene.switch.starts.load(Ordering::SeqCst), 2);

    scene.switch.guard_gone.store(true, Ordering::SeqCst);
    scene.switch.refuses.store(true, Ordering::SeqCst);
    let state = scene.at(10);
    assert!(!state.ready);
    assert_eq!(state.error.as_deref(), Some("macOS refused"));
}

#[test]
fn times_the_window_cannot_read_are_refused() {
    let trip = |seconds| LidTrip {
        closed_at: seconds,
        ended_at: Some(seconds),
        battery_at_start: None,
        battery_at_end: None,
        stop: None,
        slept_anyway: false,
    };
    let safe = 9_007_199_254_740_991;
    let json = serde_json::to_value(trip(safe)).unwrap();
    assert_eq!(
        (&json["closed_at"], &json["ended_at"]),
        (&safe.into(), &safe.into())
    );
    assert!(serde_json::to_value(trip(safe + 1)).is_err());
}

#[test]
fn only_the_chosen_apps_keep_a_closed_mac_going() {
    let machine = Arc::new(Mutex::new(Machine::default()));
    let settings = NeatiSettings {
        lid_work: LidWorkSettings {
            enabled: true,
            apps: vec!["ChatGPT".to_owned()],
            ..LidWorkSettings::default()
        },
        ..NeatiSettings::default()
    };
    let work = LidWork::new(
        Box::new(machine.clone()),
        Box::new(Arc::new(Switch::default())),
        Arc::new(SettingsAuthority::new(settings)),
    );
    let at = |second| {
        work.check(Now {
            steady: second,
            wall: second,
        })
    };
    let state = at(0);
    assert!(!state.ready, "Claude works, but was not chosen");
    assert_eq!(state.stop, Some(LidWorkStop::NothingWorks));
    machine.lock().unwrap().source = Some(LidWorkSource::App("ChatGPT".to_owned()));
    assert!(at(5).ready);
}

#[test]
fn switched_off_it_lets_go_without_a_window_that_asks() {
    let scene = scene(true);
    assert!(scene.at(0).ready);
    scene.settings.replace(saved(false)).unwrap();
    assert!(scene.work.has_work(), "it still holds this Mac");
    assert!(!scene.at(5).ready);
    assert_eq!(scene.held(), 0);
    assert!(!scene.work.has_work(), "then nothing runs");
}

#[test]
fn another_window_hears_what_the_last_check_said() {
    let scene = scene(true);
    assert!(!scene.work.is_ready(), "nobody has looked yet");
    for (second, change, ready) in [
        (0, (|_| {}) as fn(&mut Machine), true),
        (5, |machine| machine.percent = 12.0, false),
        (10, |machine| machine.percent = 90.0, true),
        (15, |machine| machine.lid_closed = None, false),
    ] {
        scene.change(change);
        assert_eq!(scene.at(second).ready, ready, "at {second}");
        assert_eq!(scene.work.is_ready(), ready, "at {second}");
    }
}

/// A closed Mac goes on through a pause, but nobody should close it then.
#[test]
fn another_window_does_not_call_a_pause_ready() {
    let scene = scene(true);
    for (second, change, closable) in [
        (0, (|_| {}) as fn(&mut Machine), true),
        (5, |machine| machine.source = None, false),
        (10, |machine| *machine = Machine::default(), true),
        (15, |machine| machine.online = false, false),
        (20, |machine| machine.online = true, true),
    ] {
        scene.change(change);
        assert!(scene.at(second).ready, "it goes on at {second}");
        assert_eq!(scene.work.is_ready(), closable, "at {second}");
    }
    // Who does not need the internet does not wait for it.
    let mut settings = saved(true);
    settings.lid_work.needs_internet = false;
    scene.settings.replace(settings).unwrap();
    scene.change(|machine| machine.online = false);
    assert!(scene.at(25).ready && scene.work.is_ready());
}

#[test]
fn switched_off_in_a_pause_it_lets_go_as_well() {
    let scene = scene(true);
    scene.at(0);
    scene.change(|machine| machine.source = None);
    assert!(scene.at(5).ready && !scene.work.is_ready());
    scene.settings.replace(saved(false)).unwrap();
    assert!(scene.work.has_work(), "it still holds this Mac");
    scene.at(10);
    assert_eq!(scene.held(), 0);
}

#[test]
fn only_the_window_asks_which_ai_apps_there_are() {
    let scene = scene(true);
    assert!(scene.at(0).ai_apps.is_empty(), "a check needs no names");
    assert_eq!(scene.work.look().ai_apps, ["Claude"]);
    scene.change(|machine| machine.lid_closed = None);
    assert!(scene.work.look().ai_apps.is_empty(), "nothing to choose");
}

#[test]
fn an_ai_app_is_offered_when_it_is_on_this_mac() {
    let home = tempfile::tempdir().unwrap();
    let apps = home.path().join("Applications");
    for app in ["Cursor.app", "Claude.app", "Solitaire.app"] {
        std::fs::create_dir_all(apps.join(app)).unwrap();
    }
    std::fs::write(apps.join("Gemini.app"), "not an app").unwrap();
    let environment = neati_platform::PlatformEnvironment::simulated(
        neati_platform::path_algebra::PathFlavor::Posix,
    )
    .with_home(home.path());
    // In the order of the rules, whatever the folder says first.
    assert_eq!(
        native::installed_ai_apps(&environment),
        ["Claude", "Cursor"]
    );
}
