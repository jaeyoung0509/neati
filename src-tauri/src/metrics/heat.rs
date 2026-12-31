//! The heat this Mac reports: the system's verdict, and how warm the chip is.
//!
//! The verdict decides; the temperature is a number beside it. Sensor names
//! differ between chips, so only names known to sit on the chip are read, and
//! a Mac without them states no temperature instead of a guess.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use sysinfo::{Component, Components};

use crate::models::{HeatLevel, HeatReading};

/// Heat changes over seconds, and asking the sensors costs tens of
/// milliseconds, so one answer serves every reading within this time.
const TEMPERATURE_LASTS: Duration = Duration::from_secs(10);

/// What a working chip can measure. Unused sensors answer with values far
/// outside of it.
const PLAUSIBLE_CELSIUS: std::ops::RangeInclusive<f32> = 1.0..=130.0;

/// Whether a sensor of this name sits on an Apple chip: its die, or one of the
/// two kinds of processor core.
fn is_on_chip(label: &str) -> bool {
    label.contains(" tdie") || label.starts_with("pACC MTR") || label.starts_with("eACC MTR")
}

/// The warmest place on the chip, from what its sensors answered.
fn warmest(readings: impl IntoIterator<Item = Option<f32>>) -> Option<f32> {
    readings
        .into_iter()
        .flatten()
        .filter(|celsius| PLAUSIBLE_CELSIUS.contains(celsius))
        .reduce(f32::max)
}

/// The sensors on the chip. Tests answer from a script.
trait ChipSensors: Send {
    fn read(&mut self) -> Option<f32>;
}

/// `None` until first asked: finding the sensors is the expensive part.
///
/// The whole list stays, although only some of it is read again: a sensor
/// taken out of it outlives the connection it was found through, and reading
/// that one ends the process.
#[derive(Default)]
struct NativeSensors(Option<Components>);

impl ChipSensors for NativeSensors {
    fn read(&mut self) -> Option<f32> {
        match &mut self.0 {
            Some(sensors) => sensors
                .iter_mut()
                .filter(|sensor| is_on_chip(sensor.label()))
                .for_each(Component::refresh),
            None => self.0 = Some(Components::new_with_refreshed_list()),
        }
        warmest(
            self.0
                .iter()
                .flat_map(|sensors| sensors.list())
                .filter(|sensor| is_on_chip(sensor.label()))
                .map(Component::temperature),
        )
    }
}

struct ChipState {
    sensors: Box<dyn ChipSensors>,
    last: Option<(Instant, Option<f32>)>,
}

pub struct HeatSampler {
    chip: Mutex<ChipState>,
    level: fn() -> Option<HeatLevel>,
}

impl Default for HeatSampler {
    fn default() -> Self {
        Self::new()
    }
}

impl HeatSampler {
    pub fn new() -> Self {
        Self::with(
            Box::<NativeSensors>::default(),
            neati_platform::heat::heat_level,
        )
    }

    fn with(sensors: Box<dyn ChipSensors>, level: fn() -> Option<HeatLevel>) -> Self {
        Self {
            chip: Mutex::new(ChipState {
                sensors,
                last: None,
            }),
            level,
        }
    }

    pub fn observe(&self) -> HeatReading {
        self.observe_at(Instant::now())
    }

    fn observe_at(&self, now: Instant) -> HeatReading {
        HeatReading {
            level: (self.level)(),
            chip_celsius: self.chip_celsius(now),
        }
    }

    fn chip_celsius(&self, now: Instant) -> Option<f32> {
        // Every field is replaced whole, so a panic elsewhere leaves nothing
        // half-written worth refusing.
        let mut chip = self
            .chip
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((read_at, celsius)) = chip.last {
            if now.saturating_duration_since(read_at) < TEMPERATURE_LASTS {
                return celsius;
            }
        }
        let celsius = chip.sensors.read();
        chip.last = Some((now, celsius));
        celsius
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Script(Vec<Option<f32>>);

    impl ChipSensors for Script {
        fn read(&mut self) -> Option<f32> {
            self.0.remove(0)
        }
    }

    #[test]
    fn only_sensors_on_the_chip_count() {
        for label in [
            "PMU tdie1",
            "PMU2 tdie8",
            "pACC MTR Temp Sensor5",
            "eACC MTR Temp Sensor0",
        ] {
            assert!(is_on_chip(label), "{label}");
        }
        // The battery, the storage, a calibration value that never moves, and a
        // graphics sensor that answers the same number while it is off.
        for label in [
            "gas gauge battery",
            "NAND CH0 temp",
            "PMU tcal",
            "PMU tdev2",
            "GPU MTR Temp Sensor1",
        ] {
            assert!(!is_on_chip(label), "{label}");
        }
    }

    #[test]
    fn the_warmest_believable_sensor_speaks_for_the_chip() {
        let readings = [Some(31.0), Some(45.5), None, Some(-22.0), Some(f32::NAN)];
        assert_eq!(warmest(readings), Some(45.5));
        assert_eq!(warmest([Some(-22.0), Some(900.0), None]), None);
        assert_eq!(warmest([]), None);
    }

    #[test]
    fn the_sensors_are_asked_once_in_ten_seconds_and_the_verdict_every_time() {
        let sampler = HeatSampler::with(Box::new(Script(vec![Some(40.0), Some(70.0)])), || {
            Some(HeatLevel::Hot)
        });
        let start = Instant::now();
        let first = sampler.observe_at(start);
        assert_eq!(first.level, Some(HeatLevel::Hot));
        assert_eq!(first.chip_celsius, Some(40.0));
        let soon = sampler.observe_at(start + Duration::from_secs(9));
        assert_eq!(soon.chip_celsius, Some(40.0));
        let later = sampler.observe_at(start + Duration::from_secs(10));
        assert_eq!(later.chip_celsius, Some(70.0));
    }

    #[test]
    fn a_mac_without_known_sensors_states_no_temperature_and_is_not_asked_again_at_once() {
        let sampler = HeatSampler::with(Box::new(Script(vec![None])), || None);
        let start = Instant::now();
        assert_eq!(sampler.observe_at(start), HeatReading::default());
        assert_eq!(
            sampler.observe_at(start + Duration::from_secs(1)),
            HeatReading::default()
        );
    }

    /// Reading a sensor again once ended the process (see `NativeSensors`).
    #[test]
    fn the_real_sensors_can_be_read_again_and_again() {
        let mut sensors = NativeSensors::default();
        sensors.read();
        let found = sensors.0.as_ref().map(|list| list.list().len());
        for _ in 0..3 {
            sensors.read();
        }
        assert!(found.is_some());
        assert_eq!(sensors.0.as_ref().map(|list| list.list().len()), found);
    }
}
