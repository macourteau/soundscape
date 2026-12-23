//! Writes the music: the harmonic plan, the notes and the instruments that play them.
//!
//! It plays one element, the drone, which holds the key note or its fifth.

use serde::{Deserialize, Serialize};

use crate::{
    audio::{BLOCK, SAMPLE_RATE},
    chance::Chance,
    element::Element,
    event::{Event, Note, NoteId, TimedEvent, Velocity},
    harmony::{Chord, HarmonicPlan, Pitch},
    instruments::InstrumentId,
    scenes::MusicalControls,
    time::{SampleTime, Tempo},
};

/// Position units in one beat. A tempo in thousandths of a beat per minute advances exactly that
/// many units per sample, so positions stay whole numbers at any tempo.
const BEAT: u64 = 60_000 * SAMPLE_RATE as u64;

/// Length of one drone note.
const SLOT: u64 = 16 * BEAT;

/// Fastest tempo glide, in thousandths of a beat per minute per block: 3.75 BPM in a second.
const TEMPO_STEP: u32 = 10;

/// The drone stays within the octave above this pitch.
const LOWEST: Pitch = Pitch(36);

/// Decides what is played, and when.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Composer {
    chance: Chance,
    /// None until the first block.
    tempo: Option<Tempo>,
    /// Musical position in units of [`BEAT`].
    position: u64,
    /// The slot that starts next.
    next_slot: u64,
    instrument: Option<InstrumentId>,
    sounding: Option<NoteId>,
    next_note: u32,
}

impl Composer {
    /// A composer at the start of a timeline.
    #[must_use]
    pub const fn new(chance: Chance) -> Self {
        Self {
            chance,
            tempo: None,
            position: 0,
            next_slot: 0,
            instrument: None,
            sounding: None,
            next_note: 0,
        }
    }

    /// Adds the events of the block that starts at `start`, in the order they apply.
    ///
    /// Blocks are composed one after the other, without gaps. The first one begins with the tempo,
    /// the harmony and the instruments.
    pub fn compose(
        &mut self,
        start: SampleTime,
        controls: MusicalControls<'_>,
        events: &mut Vec<TimedEvent>,
    ) {
        let mut emit = |time, event| events.push(TimedEvent { time, event });

        let tempo = self.tempo.map_or(controls.tempo(), |tempo| {
            tempo.towards(controls.tempo(), TEMPO_STEP)
        });
        if self.tempo.replace(tempo) != Some(tempo) {
            emit(start, Event::Tempo(tempo));
        }

        let player = controls
            .instruments(Element::Drone)
            .iter()
            .next()
            .filter(|_| controls.is_on(Element::Drone));
        if player.is_none() {
            self.release(start, &mut emit);
        }

        let units = u64::from(tempo.milli_bpm());
        let until_slot = (self.next_slot * SLOT - self.position).div_ceil(units);
        let mut note_starts = start;
        if until_slot < BLOCK as u64 {
            note_starts = start + until_slot;
            emit(
                note_starts,
                Event::Harmony(Self::plan(note_starts, controls)),
            );
            self.release(note_starts, &mut emit);
            self.next_slot += 1;
        }
        if let (Some(player), None) = (player, self.sounding) {
            if self.instrument.replace(player) != Some(player) {
                emit(
                    note_starts,
                    Event::Instrument {
                        element: Element::Drone,
                        instrument: player,
                    },
                );
            }
            let id = NoteId(self.next_note);
            self.next_note += 1;
            self.sounding = Some(id);
            emit(
                note_starts,
                Event::NoteOn(Note {
                    id,
                    element: Element::Drone,
                    pitch: self.pitch(controls),
                    velocity: Velocity(100),
                }),
            );
        }
        self.position += units * BLOCK as u64;
    }

    fn release(&mut self, time: SampleTime, emit: &mut impl FnMut(SampleTime, Event)) {
        if let Some(id) = self.sounding.take() {
            emit(
                time,
                Event::NoteOff {
                    element: Element::Drone,
                    id,
                },
            );
        }
    }

    /// The pitch of the slot that started last.
    fn pitch(&self, controls: MusicalControls<'_>) -> Pitch {
        let slot = self.next_slot - 1;
        let interval = [0, 7][self.chance.choose(Element::Drone, slot, "pitch", 2) as usize];
        controls.key().up(interval).at_or_above(LOWEST)
    }

    /// The harmony of the slot that starts at `start`: an open fifth on the key note.
    fn plan(start: SampleTime, controls: MusicalControls<'_>) -> HarmonicPlan {
        let chord = Chord::new(controls.key(), &[7]);
        let slot = SLOT.div_ceil(u64::from(controls.tempo().milli_bpm()));
        HarmonicPlan {
            key: controls.key(),
            mode: controls.mode(),
            chord,
            chord_ends: start + slot,
            next: chord,
            next_ends: start + 2 * slot,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        harmony::PitchClass,
        scenes::{Amount, ControlChange, Controls, LevelRange, Scene},
    };

    struct Desk {
        composer: Composer,
        controls: Controls,
        time: SampleTime,
    }

    impl Desk {
        fn new(seed: u32) -> Self {
            Self {
                composer: Composer::new(Chance::new(seed)),
                controls: Scene::Everyday.controls(),
                time: SampleTime(0),
            }
        }

        fn compose(&mut self, seconds: u64) -> Vec<TimedEvent> {
            let mut events = Vec::new();
            for _ in 0..seconds * u64::from(SAMPLE_RATE) / BLOCK as u64 {
                self.composer
                    .compose(self.time, self.controls.musical(), &mut events);
                self.time = self.time + BLOCK as u64;
            }
            events
        }

        fn apply(&mut self, change: ControlChange) {
            self.controls.apply(change).expect("a valid change");
        }
    }

    fn drone_level(level: u16) -> ControlChange {
        let level = Amount::try_from(level).expect("a valid amount");
        ControlChange::Level {
            element: Element::Drone,
            range: LevelRange::new(level, level).expect("a valid range"),
        }
    }

    fn notes(events: &[TimedEvent]) -> Vec<(u64, Pitch)> {
        let note = |timed: &TimedEvent| match timed.event {
            Event::NoteOn(note) => Some((timed.time.0, note.pitch)),
            _ => None,
        };
        events.iter().filter_map(note).collect()
    }

    #[test]
    fn tempo_harmony_and_instrument_come_before_the_first_note() {
        let events = Desk::new(1).compose(1);
        assert!(matches!(
            events.iter().map(|timed| timed.event).collect::<Vec<_>>()[..],
            [
                Event::Tempo(_),
                Event::Harmony(_),
                Event::Instrument { .. },
                Event::NoteOn(_)
            ]
        ));
    }

    #[test]
    fn note_starts_every_sixteen_beats_and_releases_the_one_before() {
        let events = Desk::new(1).compose(70);
        let starts: Vec<_> = notes(&events).iter().map(|note| note.0).collect();
        assert_eq!(starts, [0, 768_000, 1_536_000, 2_304_000, 3_072_000]);
        let releases = events
            .iter()
            .filter(|timed| matches!(timed.event, Event::NoteOff { .. }))
            .map(|timed| timed.time.0);
        assert_eq!(releases.collect::<Vec<_>>(), starts[1..]);
    }

    #[test]
    fn note_starts_on_the_first_sample_of_its_beat() {
        let mut desk = Desk::new(1);
        let tempo = Tempo::try_from(97_000).expect("a valid tempo");
        desk.apply(ControlChange::Tempo(tempo));
        // Sixteen beats last 475,051.5 samples.
        assert_eq!(notes(&desk.compose(15))[1].0, 475_052);
    }

    #[test]
    fn notes_come_from_the_seed_and_the_key() {
        let play = |seed| notes(&Desk::new(seed).compose(320));
        assert_eq!(play(1), play(1));
        assert_ne!(play(1), play(2));
        let key = PitchClass::D;
        assert!(play(1).iter().any(|note| note.1.class() == key));
        assert!(play(1).iter().any(|note| note.1.class() == key.up(7)));
    }

    #[test]
    fn slower_tempo_glides_and_spreads_the_notes() {
        let mut desk = Desk::new(1);
        desk.compose(1);
        desk.apply(ControlChange::Tempo(Tempo::MIN));
        let events = desk.compose(60);
        let tempos: Vec<_> = events
            .iter()
            .filter_map(|timed| match timed.event {
                Event::Tempo(tempo) => Some(tempo.milli_bpm()),
                _ => None,
            })
            .collect();
        assert_eq!(tempos.first(), Some(&59_990));
        assert_eq!(tempos.last(), Some(&30_000));
        assert_eq!(notes(&desk.compose(40)).len(), 1);
    }

    #[test]
    fn drone_is_silent_while_it_is_off() {
        let mut desk = Desk::new(1);
        desk.compose(1);
        desk.apply(drone_level(0));
        let off = desk.compose(40);
        assert!(matches!(off[0].event, Event::NoteOff { .. }));
        assert_eq!(off[0].time, SampleTime(u64::from(SAMPLE_RATE)));
        assert_eq!(notes(&off).len(), 0);
        let on_again = desk.time;
        desk.apply(drone_level(1));
        assert_eq!(notes(&desk.compose(1))[0].0, on_again.0);
    }
}
