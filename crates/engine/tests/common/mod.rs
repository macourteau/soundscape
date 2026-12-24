//! Plays the composer alone and writes down what it plays.

#![allow(dead_code, reason = "each test file uses a part of it")]

pub(crate) mod listener;

use std::collections::HashMap;

use soundscape_engine::{
    Transport,
    audio::{BLOCK, SAMPLE_RATE},
    chance::Chance,
    composer::Composer,
    element::Element,
    event::{Event, NoteId, TimedEvent},
    harmony::{HarmonicPlan, Pitch},
    instruments::{InstrumentId, InstrumentSet, Partial},
    scenes::{Amount, ControlChange, Controls, Course, LevelRange, Scene},
    time::SampleTime,
};

pub(crate) const SECOND: u64 = SAMPLE_RATE as u64;

/// The Everyday scene with one instrument for every element, so that none changes.
pub(crate) fn everyday() -> Controls {
    let mut controls = Scene::Everyday.controls();
    for element in Element::ALL {
        let every = InstrumentSet::all_for(element).iter();
        controls.instruments[element] = every.take(1).collect();
    }
    controls
}

pub(crate) fn amount(thousandths: u16) -> Amount {
    Amount::try_from(thousandths).expect("a valid amount")
}

pub(crate) fn level(element: Element, level: u16) -> ControlChange {
    let range = LevelRange::new(amount(level), amount(level)).expect("a valid range");
    ControlChange::Level { element, range }
}

/// The changes that set every control to its value in these.
pub(crate) fn everything(controls: &Controls) -> Vec<ControlChange> {
    let levels = controls.levels.iter();
    let levels = levels.map(|(element, &range)| ControlChange::Level { element, range });
    let instruments = controls.instruments.iter();
    let instruments =
        instruments.map(|(element, &allowed)| ControlChange::Instruments { element, allowed });
    let others = [
        ControlChange::Brightness(controls.brightness),
        ControlChange::Tempo(controls.tempo),
        ControlChange::Eventfulness(controls.eventfulness),
        ControlChange::Temperature(controls.temperature),
        ControlChange::Pulse(controls.pulse),
        ControlChange::BassStyle(controls.bass_style),
        ControlChange::Key(controls.key),
        ControlChange::Mode(controls.mode),
        ControlChange::KeyMayChange(controls.key_may_change),
        ControlChange::ModeMayChange(controls.mode_may_change),
        ControlChange::Reverb(controls.reverb),
        ControlChange::Echo(controls.echo),
    ];
    levels.chain(instruments).chain(others).collect()
}

/// A composer with its controls.
#[derive(Clone)]
pub(crate) struct Desk {
    pub composer: Composer,
    pub controls: Controls,
    pub transport: Transport,
    pub events: Vec<TimedEvent>,
}

impl Desk {
    pub(crate) fn new(seed: u32, controls: Controls) -> Self {
        Self {
            composer: Composer::new(Chance::new(seed)),
            transport: Transport::start(controls.tempo),
            controls,
            events: Vec::new(),
        }
    }

    /// Composes this many more seconds.
    pub(crate) fn play(&mut self, seconds: u64) -> &mut Self {
        for _ in 0..seconds * SECOND / BLOCK as u64 {
            let now = self.transport.steer(self.controls.tempo);
            let controls = self.controls.musical(Course::Free);
            self.composer.compose(now, controls, &mut self.events);
            self.transport = now.after_block();
        }
        self
    }

    pub(crate) fn apply(&mut self, change: ControlChange) -> &mut Self {
        self.controls.apply(change).expect("a valid change");
        self
    }

    pub(crate) fn transcript(&self) -> Transcript {
        Transcript::new(&self.events, self.transport.time())
    }
}

/// A note with both its ends, in samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Played {
    pub element: Element,
    pub pitch: Pitch,
    pub start: u64,
    pub end: u64,
}

/// Everything that was played, in order of time.
#[derive(Debug, PartialEq)]
pub(crate) struct Transcript {
    pub notes: Vec<Played>,
    /// Every change of the harmonic plan, with its time.
    pub plans: Vec<(u64, HarmonicPlan)>,
    /// The instrument of every element from a time on.
    instruments: Vec<(u64, Element, InstrumentId)>,
}

impl Transcript {
    /// Reads events and checks that they come in order and that every release has its note.
    pub(crate) fn new(events: &[TimedEvent], end: SampleTime) -> Self {
        assert!(events.is_sorted_by_key(|timed| timed.time));
        let mut notes: Vec<Played> = Vec::new();
        let mut plans = Vec::new();
        let mut instruments = Vec::new();
        let mut held: HashMap<NoteId, usize> = HashMap::new();
        for timed in events {
            let time = timed.time.0;
            match timed.event {
                Event::NoteOn(note) => {
                    let before = held.insert(note.id, notes.len());
                    assert_eq!(before, None, "a note's name is used once");
                    notes.push(Played {
                        element: note.element,
                        pitch: note.pitch,
                        start: time,
                        end: end.0,
                    });
                }
                Event::NoteOff { element, id } => {
                    let note = held.remove(&id).expect("a sounding note");
                    assert_eq!(notes[note].element, element);
                    notes[note].end = time;
                }
                Event::Harmony(plan) => plans.push((time, plan)),
                Event::Instrument {
                    element,
                    instrument,
                    ..
                } => instruments.push((time, element, instrument)),
                Event::Tempo(_) | Event::ShortEcho(_) | Event::LongEcho(_) => {}
            }
        }
        Self {
            notes,
            plans,
            instruments,
        }
    }

    pub(crate) fn of(&self, element: Element) -> impl Iterator<Item = &Played> + Clone {
        self.notes
            .iter()
            .filter(move |note| note.element == element)
    }

    /// When a note is no longer clearly heard. One that is struck rings on whatever its end, until
    /// it is 20 dB quieter; the others need their release.
    pub(crate) fn faded(&self, note: &Played) -> u64 {
        let mut before = self.instruments.iter().rev();
        let its = |(time, element, _): &&(u64, Element, InstrumentId)| {
            *time <= note.start && *element == note.element
        };
        let (_, _, instrument) = before.find(its).expect("an instrument plays every note");
        let after = |time: u64, seconds: f64| time + (seconds * SECOND as f64) as u64;
        let profile = &instrument.definition().profile;
        let is_own = |partial: &&Partial| (partial.ratio - 1.0).abs() < f32::EPSILON;
        let own = profile.partials.iter().find(is_own);
        let damping = own.map_or(0.0, |partial| f64::from(partial.damping));
        if damping > 0.0 {
            // Higher notes ring shorter.
            let octaves = (f64::from(note.pitch.0) - 69.0) / 12.0;
            let damping = damping * (octaves * 0.6).exp2().max(0.7);
            note.end.max(after(note.start, 10.0_f64.ln() / damping))
        } else {
            after(note.end, profile.release.into())
        }
    }

    /// The plan in force at a time.
    pub(crate) fn plan_at(&self, time: u64) -> &HarmonicPlan {
        let after = self.plans.partition_point(|(start, _)| *start <= time);
        &self.plans[after - 1].1
    }

    /// The times at which another chord starts, with that chord's plan.
    pub(crate) fn chords(&self) -> Vec<(u64, HarmonicPlan)> {
        let mut chords: Vec<(u64, HarmonicPlan)> = Vec::new();
        for &(time, plan) in &self.plans {
            if chords
                .last()
                .is_none_or(|(_, last)| last.chord_ends.0 <= time)
            {
                chords.push((time, plan));
            } else if let Some((_, last)) = chords.last_mut() {
                // The listener changed something: the same chord with another future.
                *last = plan;
            }
        }
        chords
    }
}
