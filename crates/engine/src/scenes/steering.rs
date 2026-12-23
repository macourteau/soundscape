//! What the listener does, and where that has taken the controls.

use serde::{Deserialize, Serialize};

use super::{ControlChange, ControlError, Controls, Course, Temperature, course::Thermometer};
use crate::time::SampleTime;

/// Something the listener did, from one block on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum Change {
    /// Sets one control.
    Set(ControlChange),
    /// Sets where harmony and instruments are heading. A moment that has not come yet, because the
    /// listener went back since, counts as the present one.
    Course(Course),
}

impl From<ControlChange> for Change {
    fn from(change: ControlChange) -> Self {
        Self::Set(change)
    }
}

/// The controls as the listener has set them, and everything that moves by itself towards that.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Steering {
    set: Controls,
    course: Course,
    thermometer: Thermometer,
}

impl Steering {
    pub(crate) fn new(controls: Controls) -> Self {
        Self {
            set: controls,
            course: Course::Free,
            thermometer: Thermometer::at(controls.temperature),
        }
    }

    /// Applies a change from the block on that starts now.
    pub(crate) fn apply(&mut self, change: Change, now: SampleTime) -> Result<(), ControlError> {
        match change {
            Change::Set(change) => {
                self.set.apply(change)?;
                // A key or mode chosen now is where the music should stay.
                if let Some(moment) = self.course.moment_mut() {
                    match change {
                        ControlChange::Key(key) => moment.key = key,
                        ControlChange::Mode(mode) => moment.mode = mode,
                        _ => {}
                    }
                }
            }
            Change::Course(mut course) => {
                if let Some(moment) = course.moment_mut() {
                    moment.time = moment.time.min(now);
                }
                self.course = course;
            }
        }
        Ok(())
    }

    /// Lets everything that moves by itself take its step to the block that starts now.
    pub(crate) fn advance(&mut self, now: SampleTime) {
        if self.course.is_over(now) {
            self.course = Course::Free;
        }
        self.thermometer
            .follow(self.course, self.set.temperature, now);
    }

    /// The controls as the listener has set them.
    pub(crate) const fn set(&self) -> &Controls {
        &self.set
    }

    pub(crate) const fn course(&self) -> Course {
        self.course
    }

    /// The controls that are in force at this moment.
    pub(crate) fn current(&self) -> Controls {
        Controls {
            temperature: self.thermometer.reading(),
            ..self.set
        }
    }

    pub(crate) fn temperature(&self, now: SampleTime) -> Temperature {
        Temperature {
            now: self.thermometer.reading(),
            holds_until: self.course.holds_until(now),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        audio::BLOCK,
        harmony::{Chord, Mode, PitchClass},
        instruments::InstrumentSet,
        scenes::{Amount, Moment, Scene},
        time::seconds,
    };

    fn moment(time: u64) -> Moment {
        Moment {
            time: SampleTime(time),
            key: PitchClass::D,
            mode: Mode::Dorian,
            chord: Chord::new(PitchClass::D, &[3, 7]),
            instruments: InstrumentSet::default(),
        }
    }

    /// Lets this many seconds pass and returns the temperature after each.
    fn pass(steering: &mut Steering, now: &mut u64, length: u32) -> Vec<u16> {
        let mut readings = Vec::new();
        for _ in 0..length {
            for _ in 0..seconds(1) / BLOCK as u64 {
                steering.advance(SampleTime(*now));
                *now += BLOCK as u64;
            }
            let reading = steering.temperature(SampleTime(*now)).now;
            assert_eq!(steering.current().temperature, reading);
            readings.push(reading.thousandths());
        }
        readings
    }

    fn slowly(readings: &[u16]) -> bool {
        readings
            .windows(2)
            .all(|pair| pair[0].abs_diff(pair[1]) <= 51)
    }

    #[test]
    fn temperature_falls_holds_and_comes_back_when_the_music_stays() {
        let mut steering = Steering::new(Scene::Everyday.controls());
        let mut now = 0;
        assert_eq!(pass(&mut steering, &mut now, 3), [420, 420, 420]);
        let start = now;
        let stay = Change::Course(Course::Stay(moment(start)));
        steering
            .apply(stay, SampleTime(now))
            .expect("a valid change");
        let holds_until =
            |steering: &Steering, now| steering.temperature(SampleTime(now)).holds_until;
        let end = SampleTime(start + seconds(900));
        assert_eq!(holds_until(&steering, now), Some(end));

        let falling = pass(&mut steering, &mut now, 10);
        assert!(slowly(&falling) && falling.is_sorted_by(|a, b| a >= b));
        assert_eq!(falling[9], 60);
        let held = pass(&mut steering, &mut now, 890);
        assert!(held.iter().all(|&reading| reading == 60));
        assert_eq!(holds_until(&steering, now), None);
        let rising = pass(&mut steering, &mut now, 900);
        assert!(slowly(&rising) && rising.is_sorted());
        assert!(
            (239..=241).contains(&rising[899]),
            "halfway after 15 minutes"
        );
        pass(&mut steering, &mut now, 901);
        assert_eq!(steering.temperature(SampleTime(now)).now.thousandths(), 420);
        assert_eq!(steering.course(), Course::Free);
        assert_eq!(steering.set().temperature.thousandths(), 420);
    }

    #[test]
    fn temperature_rises_and_settles_when_the_music_moves_on() {
        for (set, highest) in [(420, 840), (900, 1000)] {
            let mut controls = Scene::Everyday.controls();
            controls.temperature = Amount::permille(set);
            let mut steering = Steering::new(controls);
            let mut now = seconds(60);
            let move_on = Change::Course(Course::MoveOn(moment(now)));
            steering
                .apply(move_on, SampleTime(now))
                .expect("a valid change");
            let readings = pass(&mut steering, &mut now, 240);
            assert!(slowly(&readings));
            let peak = readings.iter().max().expect("a reading");
            assert!((highest - 20..=highest).contains(peak), "{peak}");
            let peak_at = readings.iter().position(|reading| reading == peak);
            assert!(peak_at < Some(12));
            assert_eq!(readings[239], set);
            pass(&mut steering, &mut now, 481);
            assert_eq!(steering.course(), Course::Free);
        }
    }

    #[test]
    fn lower_temperature_than_that_of_staying_is_kept() {
        let mut controls = Scene::Everyday.controls();
        controls.temperature = Amount::permille(20);
        let mut steering = Steering::new(controls);
        let stay = Change::Course(Course::Stay(moment(0)));
        steering.apply(stay, SampleTime(0)).expect("a valid change");
        assert_eq!(pass(&mut steering, &mut 0, 30)[29], 20);
    }

    #[test]
    fn moment_that_has_not_come_yet_counts_as_the_present_one() {
        let mut steering = Steering::new(Scene::Everyday.controls());
        for (time, expected) in [(90, 50), (50, 50), (20, 20)] {
            let stay = Change::Course(Course::Stay(moment(time)));
            steering
                .apply(stay, SampleTime(50))
                .expect("a valid change");
            assert_eq!(steering.course(), Course::Stay(moment(expected)));
        }
    }
}
