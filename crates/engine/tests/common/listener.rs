//! A listener who keeps changing the controls while the engine plays.

use soundscape_engine::{
    Engine,
    audio::{BLOCK, SAMPLE_RATE},
    element::Element,
    event::Event,
    harmony::{Mode, PitchClass},
    instruments::InstrumentSet,
    scenes::{BassStyle, Change, ControlChange, Course, LevelRange, Moment},
    time::Tempo,
};

use super::amount;

/// Blocks in one second.
pub(crate) const SECOND: usize = SAMPLE_RATE as usize / BLOCK;

/// The elements that have a choice of instruments.
const CHANGING: [Element; 7] = [
    Element::TunedNoise,
    Element::Drone,
    Element::Pads,
    Element::Bass,
    Element::Bells,
    Element::Leads,
    Element::Percussion,
];

/// Changes in one round.
const CHANGES: usize = 12 + CHANGING.len();

/// The changes, in order. They go round: every control moves back and forth, and every element
/// gets the next of its instruments.
///
/// `moment` is that of the music to change.
pub(crate) fn change(moment: Option<Moment>, number: usize) -> Change {
    let round = number / CHANGES;
    let there = round.is_multiple_of(2);
    let [low, high] = [100, 900].map(amount);
    let moved = if there { high } else { low };
    let change = match number % CHANGES {
        0 => ControlChange::Eventfulness(amount(1000)),
        1 => ControlChange::Tempo(if there { Tempo::MAX } else { Tempo::MIN }),
        2 => ControlChange::Key(PitchClass::D.up(round as u8 * 7)),
        3 => ControlChange::Mode(Mode::ALL[round % Mode::ALL.len()]),
        4 => ControlChange::Pulse(moved),
        5 => ControlChange::Brightness(moved),
        6 => ControlChange::Reverb(moved),
        7 => ControlChange::Echo(moved),
        8 if there => ControlChange::BassStyle(BassStyle::Plucked),
        8 => ControlChange::BassStyle(BassStyle::Long),
        9 => ControlChange::Level {
            element: Element::Drone,
            // Off every other time.
            range: LevelRange::new(amount(0), amount(if there { 0 } else { 700 }))
                .expect("a valid range"),
        },
        10 => ControlChange::Temperature(moved),
        11 => {
            let moment = moment.expect("the music has begun");
            let course = [Course::Stay, Course::MoveOn][round % 2];
            return Change::Course(course(moment));
        }
        index => {
            let element = CHANGING[index - 12];
            let every = || InstrumentSet::all_for(element).iter();
            let next = every().nth(round % every().count());
            let allowed = next.into_iter().collect();
            ControlChange::Instruments { element, allowed }
        }
    };
    // Every third one is a small scene change.
    if number.is_multiple_of(3) {
        Change::Glide(change)
    } else {
        Change::Set(change)
    }
}

/// Makes the change that belongs to a second of the music.
pub(crate) fn listen(engine: &mut Engine, second: usize) {
    let change = change(engine.moment(), second);
    engine.apply(change).expect("a valid change");
}

/// What happened in a stretch of music.
#[derive(Debug, Default)]
pub(crate) struct Seen {
    chords: usize,
    bells: usize,
    leads: usize,
    strokes: usize,
    instruments: usize,
}

impl Seen {
    pub(crate) fn add(&mut self, event: &Event) {
        match event {
            Event::Harmony(_) => self.chords += 1,
            Event::Instrument { .. } => self.instruments += 1,
            Event::NoteOn(note) if note.element == Element::Bells => self.bells += 1,
            Event::NoteOn(note) if note.element == Element::Leads => self.leads += 1,
            Event::NoteOn(note) if note.element == Element::Percussion => self.strokes += 1,
            _ => {}
        }
    }

    /// Fails unless there was some of everything.
    pub(crate) fn assert_varied(&self) {
        let Self {
            chords,
            bells,
            leads,
            strokes,
            instruments,
        } = *self;
        assert!(
            chords.min(bells) >= 6 && leads >= 3 && strokes >= 40 && instruments >= 20,
            "{self:?}"
        );
    }
}
