//! What the listener does, and where that has taken the controls.

use serde::{Deserialize, Serialize};

use super::{ControlChange, ControlError, Controls, Course, Temperature, course::Thermometer};
use crate::time::{SampleTime, seconds};

/// Something the listener did, from one block on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum Change {
    /// Sets one control.
    Set(ControlChange),
    /// Sets one control as part of a scene change, which takes 25 seconds. All of these that are
    /// made at the same time are one scene change.
    ///
    /// Amounts and levels glide to their values. An element that enters or leaves plays all the
    /// while. Everything else starts to go to its value at once.
    Glide(ControlChange),
    /// Sets where harmony and instruments are heading. A moment that has not come yet, because the
    /// listener went back since, counts as the present one.
    Course(Course),
}

impl From<ControlChange> for Change {
    fn from(change: ControlChange) -> Self {
        Self::Set(change)
    }
}

/// How long a scene change takes.
const SCENE_CHANGE: u64 = seconds(25);

/// A scene change that is under way.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct SceneChange {
    start: SampleTime,
    /// The controls that were in force at its start.
    from: Controls,
    /// What the listener had set until then.
    before: Setting,
    /// What cancelling the scene change that this one interrupted would have gone back to. None if
    /// there was nothing to cancel. A scene change that goes there is itself the cancelling.
    interrupted: Option<Controls>,
}

impl SceneChange {
    /// Takes in a control that the listener sets meanwhile. It takes effect at once and outlives
    /// every cancelling, so it belongs to all that a scene change comes from or goes back to.
    fn take_in(&mut self, change: ControlChange) -> Result<(), ControlError> {
        // Naming every field makes the compiler ask about another one.
        let Self {
            start: _,
            from,
            before,
            interrupted,
        } = self;
        from.apply(change)?;
        before.apply(change)?;
        interrupted
            .as_mut()
            .map_or(Ok(()), |controls| controls.apply(change))
    }
}

/// Everything that the listener sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setting {
    /// The value of every control.
    pub controls: Controls,
    /// Where harmony and instruments are heading.
    pub course: Course,
}

/// The controls as the listener has set them, and everything that moves by itself towards that.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Steering {
    set: Setting,
    thermometer: Thermometer,
    scene_change: Option<SceneChange>,
}

impl Steering {
    /// Everything at the value that these controls have.
    #[must_use]
    pub fn new(controls: Controls) -> Self {
        Self {
            set: Setting {
                controls,
                course: Course::Free,
            },
            thermometer: Thermometer::at(controls.temperature),
            scene_change: None,
        }
    }

    /// Applies a change from the block on that starts now.
    ///
    /// # Errors
    ///
    /// When the change is invalid. Nothing changes then.
    pub fn apply(&mut self, change: Change, now: SampleTime) -> Result<(), ControlError> {
        match change {
            Change::Set(change) => {
                self.set.apply(change)?;
                if let Some(scene_change) = &mut self.scene_change {
                    scene_change.take_in(change)?;
                }
            }
            Change::Glide(change) => {
                let mut set = self.set;
                set.apply(change)?;
                if self.scene_change.is_none_or(|running| running.start != now) {
                    self.scene_change = Some(SceneChange {
                        start: now,
                        from: self.current(now),
                        before: self.set,
                        interrupted: self.before_scene_change().map(|before| before.controls),
                    });
                }
                self.set = set;
            }
            Change::Course(mut course) => {
                if let Some(moment) = course.moment_mut() {
                    moment.time = moment.time.min(now);
                }
                self.set.course = course;
            }
        }
        Ok(())
    }

    /// Lets everything that moves by itself take its step to the block that starts now.
    pub(crate) fn advance(&mut self, now: SampleTime) {
        if self.set.course.is_over(now) {
            self.set.course = Course::Free;
        }
        self.scene_change
            .take_if(|scene_change| now - scene_change.start >= SCENE_CHANGE);
        let Setting { controls, course } = self.set;
        self.thermometer.follow(course, controls.temperature, now);
    }

    /// What the listener has set. The music may still be on its way there.
    #[must_use]
    pub const fn set(&self) -> &Setting {
        &self.set
    }

    /// What cancelling the scene change that is under way goes back to. None if there is none, or
    /// if it has been cancelled.
    #[must_use]
    pub fn before_scene_change(&self) -> Option<&Setting> {
        let scene_change = self.scene_change.as_ref()?;
        let is_cancelled = scene_change.interrupted == Some(self.set.controls);
        (!is_cancelled).then_some(&scene_change.before)
    }

    /// The controls that are in force at a moment.
    #[must_use]
    pub fn current(&self, now: SampleTime) -> Controls {
        let to = self.set.controls;
        let on_the_way = match &self.scene_change {
            Some(SceneChange { start, from, .. }) if now - *start < SCENE_CHANGE => {
                from.blend(&to, eased(now - *start, SCENE_CHANGE))
            }
            _ => to,
        };
        Controls {
            temperature: self.thermometer.reading(),
            ..on_the_way
        }
    }

    /// The temperature as it is.
    #[must_use]
    pub fn temperature(&self, now: SampleTime) -> Temperature {
        Temperature {
            now: self.thermometer.reading(),
            holds_until: self.set.course.holds_until(now),
        }
    }
}

/// Progress that starts and ends gently, in whole thousandths because music follows it.
const fn eased(past: u64, length: u64) -> u32 {
    let even = 1000 * past / length;
    (even * even * (3000 - 2 * even) / 1_000_000) as u32
}

impl Setting {
    fn apply(&mut self, change: ControlChange) -> Result<(), ControlError> {
        self.controls.apply(change)?;
        // A key or mode chosen now is where the music should stay.
        if let Some(moment) = self.course.moment_mut() {
            match change {
                ControlChange::Key(key) => moment.key = key,
                ControlChange::Mode(mode) => moment.mode = mode,
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        audio::BLOCK,
        element::Element,
        harmony::{Chord, Mode, PitchClass},
        instruments::{InstrumentId, InstrumentSet},
        scenes::{Amount, BassStyle, LevelRange, Moment, Pull, Scene},
        time::Tempo,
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
            assert_eq!(steering.current(SampleTime(*now)).temperature, reading);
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
        assert!(slowly(&[420, falling[0]]) && slowly(&falling));
        assert!(falling.is_sorted_by(|a, b| a >= b));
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
        assert_eq!(steering.set().course, Course::Free);
        assert_eq!(steering.set().controls.temperature.thousandths(), 420);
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
            assert!(slowly(&[set, readings[0]]) && slowly(&readings));
            let peak = readings.iter().max().expect("a reading");
            assert!((highest - 20..=highest).contains(peak), "{peak}");
            let peak_at = readings.iter().position(|reading| reading == peak);
            assert!(peak_at < Some(12));
            assert_eq!(readings[239], set);
            pass(&mut steering, &mut now, 481);
            assert_eq!(steering.set().course, Course::Free);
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
            assert_eq!(steering.set().course, Course::Stay(moment(expected)));
        }
    }

    #[test]
    fn key_and_mode_chosen_later_belong_to_the_moment() {
        let mut steering = Steering::new(Scene::Everyday.controls());
        let mut expected = moment(0);
        (expected.key, expected.mode) = (PitchClass::C, Mode::Minor);
        let stay = Change::Course(Course::Stay(moment(0)));
        let key = ControlChange::Key(expected.key).into();
        let mode = ControlChange::Mode(expected.mode).into();
        for change in [stay, key, mode] {
            let now = SampleTime(0);
            steering.apply(change, now).expect("a valid change");
        }
        assert_eq!(steering.set().course, Course::Stay(expected));
    }

    #[test]
    fn harmony_is_done_with_a_moment_before_the_instruments_are() {
        let move_on = Course::MoveOn(moment(0));
        let [harmony, instruments] = [seconds(120), seconds(720)];
        let later = SampleTime(harmony);
        assert_eq!(move_on.pull(later, harmony), Pull::None);
        assert_eq!(move_on.pull(later, instruments), Pull::Away(moment(0)));
    }

    /// A scene that differs from Everyday in everything.
    fn other_scene() -> Vec<ControlChange> {
        let level = |element, low, high| ControlChange::Level {
            element,
            range: LevelRange::between(low, high),
        };
        vec![
            level(Element::Drone, 0, 0),
            level(Element::Percussion, 200, 400),
            level(Element::Noise, 700, 900),
            ControlChange::Instruments {
                element: Element::Drone,
                allowed: [InstrumentId::SoftReed].into_iter().collect(),
            },
            ControlChange::Instruments {
                element: Element::Pads,
                allowed: [InstrumentId::BowedMetal].into_iter().collect(),
            },
            ControlChange::Brightness(Amount::permille(1000)),
            ControlChange::Tempo(Tempo::MAX),
            ControlChange::Eventfulness(Amount::permille(0)),
            ControlChange::Temperature(Amount::permille(900)),
            ControlChange::Pulse(Amount::permille(1000)),
            ControlChange::BassStyle(BassStyle::Plucked),
            ControlChange::Key(PitchClass::D.up(3)),
            ControlChange::Mode(Mode::Minor),
            ControlChange::Reverb(Amount::permille(100)),
            ControlChange::Echo(Amount::permille(900)),
        ]
    }

    fn change_scene(steering: &mut Steering, changes: &[ControlChange], now: u64) {
        for &change in changes {
            let change = Change::Glide(change);
            steering
                .apply(change, SampleTime(now))
                .expect("a valid change");
        }
    }

    #[test]
    fn scene_change_glides_and_then_everything_is_at_its_value() {
        let everyday = Scene::Everyday.controls();
        let mut steering = Steering::new(everyday);
        let mut now = seconds(10);
        change_scene(&mut steering, &other_scene(), now);
        assert_eq!(
            steering.before_scene_change().map(|set| set.controls),
            Some(everyday)
        );
        let scene = steering.set().controls;
        assert_ne!(scene, everyday);

        let first = steering.current(SampleTime(now));
        let amounts =
            |of: &Controls| [of.brightness, of.eventfulness, of.pulse, of.reverb, of.echo];
        assert_eq!(amounts(&first), amounts(&everyday));
        // What cannot glide begins at once, but nothing changes about an element that leaves.
        assert_eq!((first.key, first.tempo), (scene.key, scene.tempo));
        assert_eq!(
            first.instruments[Element::Pads],
            scene.instruments[Element::Pads]
        );
        assert_eq!(
            first.instruments[Element::Drone],
            everyday.instruments[Element::Drone]
        );
        let mut last = first;
        for _ in 0..25 {
            assert!(steering.before_scene_change().is_some());
            pass(&mut steering, &mut now, 1);
            let current = steering.current(SampleTime(now));
            assert!(current.brightness >= last.brightness && current.echo >= last.echo);
            assert!(current.eventfulness <= last.eventfulness);
            assert!(current.brightness.thousandths() - last.brightness.thousandths() < 40);
            last = current;
            if now < seconds(35) {
                assert!(current.musical(Course::Free).is_on(Element::Drone));
                assert!(current.musical(Course::Free).is_on(Element::Percussion));
            }
        }
        let halfway = last;
        pass(&mut steering, &mut now, 1);
        assert_eq!(steering.current(SampleTime(now)), scene, "{halfway:?}");
        assert_eq!(steering.before_scene_change(), None);
        assert!(
            !steering
                .current(SampleTime(now))
                .musical(Course::Free)
                .is_on(Element::Drone)
        );
    }

    #[test]
    fn cancelled_scene_change_glides_back_from_where_it_was() {
        let everyday = Scene::Everyday.controls();
        let mut steering = Steering::new(everyday);
        let mut now = 0;
        pass(&mut steering, &mut now, 1);
        change_scene(&mut steering, &other_scene(), now);
        pass(&mut steering, &mut now, 10);
        // The listener's own change outlives the scene change.
        let reverb = ControlChange::Reverb(Amount::permille(777));
        steering
            .apply(reverb.into(), SampleTime(now))
            .expect("a valid change");
        let middle = steering.current(SampleTime(now));
        assert_eq!(middle.reverb.thousandths(), 777);
        assert!(middle.brightness > everyday.brightness);

        let back = steering
            .before_scene_change()
            .expect("a scene change")
            .controls;
        let mut expected = everyday;
        expected.reverb = middle.reverb;
        assert_eq!(back, expected);
        change_scene(&mut steering, &everything(&back), now);
        assert_eq!(steering.before_scene_change(), None, "it is cancelled");
        let turning = steering.current(SampleTime(now));
        assert_eq!(turning.brightness, middle.brightness);
        assert_eq!(
            turning.levels[Element::Noise],
            middle.levels[Element::Noise]
        );
        pass(&mut steering, &mut now, 26);
        assert_eq!(steering.current(SampleTime(now)), expected);
    }

    /// Goes to [`other_scene`] at 1 second and back at 11.
    fn cancelled() -> (Steering, u64) {
        let everyday = Scene::Everyday.controls();
        let mut steering = Steering::new(everyday);
        let mut now = 0;
        pass(&mut steering, &mut now, 1);
        change_scene(&mut steering, &other_scene(), now);
        pass(&mut steering, &mut now, 10);
        change_scene(&mut steering, &everything(&everyday), now);
        (steering, now)
    }

    #[test]
    fn cancelled_scene_change_stays_cancelled_whatever_the_listener_sets() {
        let (mut steering, mut now) = cancelled();
        for change in other_scene() {
            pass(&mut steering, &mut now, 1);
            steering
                .apply(change.into(), SampleTime(now))
                .expect("a valid change");
            assert_eq!(steering.before_scene_change(), None, "after {change:?}");
        }
    }

    #[test]
    fn control_set_together_with_the_cancelling_takes_its_place() {
        // While playback is paused, a choice replaces what the cancelling does to that control.
        let everyday = Scene::Everyday.controls();
        for change in other_scene() {
            let mut steering = Steering::new(everyday);
            change_scene(&mut steering, &other_scene(), 0);
            let back = everything(&everyday).into_iter().zip(other_scene());
            let others = back.filter(|(_, other)| *other != change);
            let others: Vec<_> = others.map(|(back, _)| back).collect();
            change_scene(&mut steering, &others, seconds(10));
            steering
                .apply(change.into(), SampleTime(seconds(10)))
                .expect("a valid change");
            assert_eq!(steering.before_scene_change(), None, "{change:?}");
        }
    }

    #[test]
    fn scene_chosen_again_after_its_cancelling_can_be_cancelled_again() {
        let everyday = Scene::Everyday.controls();
        let (mut steering, mut now) = cancelled();
        for _ in 0..2 {
            pass(&mut steering, &mut now, 5);
            change_scene(&mut steering, &other_scene(), now);
            let before = steering.before_scene_change().map(|set| set.controls);
            assert_eq!(before, Some(everyday));
            pass(&mut steering, &mut now, 5);
            change_scene(&mut steering, &everything(&everyday), now);
            assert_eq!(steering.before_scene_change(), None);
        }
    }

    /// The changes that set what [`other_scene`] sets.
    fn everything(controls: &Controls) -> Vec<ControlChange> {
        let changes = other_scene().into_iter();
        changes
            .map(|change| match change {
                ControlChange::Level { element, .. } => ControlChange::Level {
                    element,
                    range: controls.levels[element],
                },
                ControlChange::Instruments { element, .. } => ControlChange::Instruments {
                    element,
                    allowed: controls.instruments[element],
                },
                ControlChange::Tempo(_) => ControlChange::Tempo(controls.tempo),
                ControlChange::Eventfulness(_) => {
                    ControlChange::Eventfulness(controls.eventfulness)
                }
                ControlChange::Temperature(_) => ControlChange::Temperature(controls.temperature),
                ControlChange::Pulse(_) => ControlChange::Pulse(controls.pulse),
                ControlChange::BassStyle(_) => ControlChange::BassStyle(controls.bass_style),
                ControlChange::Key(_) => ControlChange::Key(controls.key),
                ControlChange::Mode(_) => ControlChange::Mode(controls.mode),
                ControlChange::Reverb(_) => ControlChange::Reverb(controls.reverb),
                ControlChange::Echo(_) => ControlChange::Echo(controls.echo),
                ControlChange::Brightness(_) => ControlChange::Brightness(controls.brightness),
                change => change,
            })
            .collect()
    }

    #[test]
    fn refused_change_begins_no_scene_change() {
        let mut steering = Steering::new(Scene::Everyday.controls());
        let nothing = ControlChange::Instruments {
            element: Element::Pads,
            allowed: InstrumentSet::default(),
        };
        assert!(
            steering
                .apply(Change::Glide(nothing), SampleTime(0))
                .is_err()
        );
        assert_eq!(steering.before_scene_change(), None);
    }
}
