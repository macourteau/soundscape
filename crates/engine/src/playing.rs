use serde::{Deserialize, Serialize};

use crate::{
    echo::ShortEcho,
    element::{Element, PerElement},
    event::{Event, Note},
    harmony::HarmonicPlan,
    instruments::{InstrumentId, InstrumentSet},
    time::Tempo,
};

/// What is in force at one moment of the music: the tempo, the harmony, the short echo, every
/// element's instrument and the notes that are held.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Playing {
    tempo: Option<Tempo>,
    harmony: Option<HarmonicPlan>,
    /// None while it is the one that a timeline starts with.
    short_echo: Option<ShortEcho>,
    instruments: PerElement<Option<InstrumentId>>,
    /// In the order they started.
    held: Vec<HeldNote>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct HeldNote {
    note: Note,
    /// The instrument that plays it, which may be an outgoing one.
    instrument: Option<InstrumentId>,
}

impl Playing {
    /// More notes than the elements hold together.
    const ROOM: usize = 24;

    /// Makes room for new notes, so that following them allocates no memory.
    pub(crate) fn make_room(&mut self) {
        self.held
            .reserve(Self::ROOM.saturating_sub(self.held.len()));
    }

    /// The harmony, once there is one.
    pub(crate) const fn harmony(&self) -> Option<HarmonicPlan> {
        self.harmony
    }

    /// The instrument of every element that has been heard.
    pub(crate) fn instruments(&self) -> InstrumentSet {
        self.instruments.iter().filter_map(|(_, &id)| id).collect()
    }

    /// The events that lead from silence to this moment.
    #[must_use]
    pub fn events(&self) -> Vec<Event> {
        let mut events: Vec<_> = self.tempo.map(Event::Tempo).into_iter().collect();
        events.extend(self.harmony.map(Event::Harmony));
        events.extend(self.short_echo.map(Event::ShortEcho));
        for (element, latest) in self.instruments.iter() {
            let notes = self.held.iter().filter(|held| held.note.element == element);
            let notes = notes.map(|held| (held.instrument, Some(held.note)));
            let mut current = None;
            for (instrument, note) in notes.chain([(*latest, None)]) {
                if current != instrument {
                    current = instrument;
                    events.extend(instrument.map(|instrument| Event::Instrument {
                        element,
                        instrument,
                        gradual: false,
                    }));
                }
                events.extend(note.map(Event::NoteOn));
            }
        }
        events
    }

    /// The releases of every held note.
    pub(crate) fn releases(&self) -> impl Iterator<Item = Event> {
        self.held.iter().map(|held| Event::NoteOff {
            element: held.note.element,
            id: held.note.id,
        })
    }

    /// Keeps only the notes that sound for a long time by nature. Those of the other elements
    /// belong to the moment they were played in.
    pub(crate) fn without_short_notes(mut self) -> Self {
        self.held.retain(|held| match held.note.element {
            Element::Noise
            | Element::TunedNoise
            | Element::Drone
            | Element::Pads
            | Element::Bass => true,
            Element::Bells | Element::Leads | Element::Percussion => false,
        });
        self
    }

    /// Takes in an event. Returns false if it means nothing at this moment: the release of a note
    /// that is not held.
    pub(crate) fn follow(&mut self, event: &Event) -> bool {
        match *event {
            Event::Tempo(tempo) => self.tempo = Some(tempo),
            Event::Harmony(plan) => self.harmony = Some(plan),
            Event::Instrument {
                element,
                instrument,
                gradual,
            } => {
                let before = self.instruments[element].replace(instrument);
                if gradual {
                    let along = |held: &&mut HeldNote| {
                        held.note.element == element && held.instrument == before
                    };
                    for held in self.held.iter_mut().filter(along) {
                        held.instrument = Some(instrument);
                    }
                }
            }
            Event::NoteOn(note) => self.held.push(HeldNote {
                note,
                instrument: self.instruments[note.element],
            }),
            Event::NoteOff { id, .. } => {
                let before = self.held.len();
                self.held.retain(|held| held.note.id != id);
                return self.held.len() < before;
            }
            Event::ShortEcho(echo) => self.short_echo = Some(echo),
            // Like a short note, a phrase in the long echo belongs to the moment it was played in.
            Event::LongEcho(_) => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        event::{NoteId, Velocity},
        harmony::Pitch,
    };

    fn note_on(id: u32, element: Element) -> Event {
        Event::NoteOn(Note {
            id: NoteId(id),
            element,
            pitch: Pitch(60),
            velocity: Velocity(100),
        })
    }

    fn note_off(id: u32, element: Element) -> Event {
        Event::NoteOff {
            element,
            id: NoteId(id),
        }
    }

    fn after(events: &[Event]) -> Playing {
        let mut playing = Playing::default();
        for event in events {
            playing.follow(event);
        }
        playing
    }

    #[test]
    fn gives_back_only_what_is_still_in_force() {
        let organ = Event::Instrument {
            element: Element::Drone,
            instrument: InstrumentId::SlowOrgan,
            gradual: false,
        };
        let playing = after(&[
            Event::Tempo(Tempo::MIN),
            Event::ShortEcho(ShortEcho::PingPong),
            organ,
            note_on(1, Element::Drone),
            Event::Tempo(Tempo::MAX),
            note_on(2, Element::Drone),
            note_off(1, Element::Drone),
        ]);
        let expected = [
            Event::Tempo(Tempo::MAX),
            Event::ShortEcho(ShortEcho::PingPong),
            organ,
            note_on(2, Element::Drone),
        ];
        assert_eq!(playing.events(), expected);
        let releases: Vec<_> = playing.releases().collect();
        assert_eq!(releases, [note_off(2, Element::Drone)]);
    }

    #[test]
    fn held_note_keeps_the_instrument_it_was_played_on() {
        let element = Element::Drone;
        let instruments = InstrumentSet::all_for(element).iter();
        let played: Vec<_> = instruments.zip(0..).collect();
        let changes = played.iter().flat_map(|&(instrument, id)| {
            let change = Event::Instrument {
                element,
                instrument,
                gradual: false,
            };
            [change, note_on(id, element)]
        });
        let changes: Vec<_> = changes.collect();
        assert_eq!(after(&changes).events(), changes);
    }

    #[test]
    fn held_note_goes_along_with_a_gradual_change() {
        let element = Element::Drone;
        let change = |instrument, gradual| Event::Instrument {
            element,
            instrument,
            gradual,
        };
        let reed = change(InstrumentId::SoftReed, false);
        let playing = after(&[
            reed,
            note_on(1, element),
            change(InstrumentId::BowedMetal, false),
            note_on(2, element),
            change(InstrumentId::WarmAnalogue, true),
        ]);
        let analogue = change(InstrumentId::WarmAnalogue, false);
        let expected = [reed, note_on(1, element), analogue, note_on(2, element)];
        assert_eq!(playing.events(), expected);
    }

    #[test]
    fn release_of_a_note_that_is_not_held_means_nothing() {
        let mut playing = after(&[note_on(1, Element::Pads)]);
        assert!(!playing.follow(&note_off(2, Element::Pads)));
        assert!(playing.follow(&note_off(1, Element::Pads)));
        assert!(!playing.follow(&note_off(1, Element::Pads)));
    }

    #[test]
    fn bells_leads_and_percussion_are_the_short_notes() {
        let all = Element::ALL.map(|element| note_on(element as u32, element));
        let kept = after(&all).without_short_notes().events();
        assert_eq!(kept, all[..5]);
    }
}
