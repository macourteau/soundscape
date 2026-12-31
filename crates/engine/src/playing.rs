use serde::{Deserialize, Serialize};

use crate::{
    echo::{LongEcho, Repeats, ShortEcho},
    element::{Element, PerElement},
    event::{Event, Note, TimedEvent},
    harmony::HarmonicPlan,
    instruments::{InstrumentId, InstrumentSet, MORPH},
    time::{SampleTime, Tempo},
};

/// What is in force at one moment of the music: the tempo, the harmony, the echoes, every element's
/// instrument and the notes that are held.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Playing {
    tempo: Option<Tempo>,
    harmony: Option<HarmonicPlan>,
    /// None while it is the one that a timeline starts with.
    short_echo: Option<ShortEcho>,
    /// None while the long echo rests.
    phrase: Option<Phrase>,
    players: PerElement<Players>,
    /// In the order they started.
    held: Vec<HeldNote>,
}

/// A phrase that the long echo repeats.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Phrase {
    opened: SampleTime,
    element: Element,
    repeats: Repeats,
    /// Whether the echo still gets new notes.
    is_open: bool,
}

/// The instruments of an element, as a performer has them. One before these is silenced, whatever it
/// still plays.
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
struct Players {
    /// It plays new notes. None until the element is first heard.
    current: Option<Instrument>,
    /// It finishes its notes, and may come back with them or go on turning into another one.
    outgoing: Option<Instrument>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Instrument {
    id: InstrumentId,
    /// The instrument that turned into this one, and when that began.
    grown_from: Option<(InstrumentId, SampleTime)>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct HeldNote {
    note: Note,
    is_outgoing: bool,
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
        let all = self.players.iter();
        all.filter_map(|(_, players)| Some(players.current.as_ref()?.id))
            .collect()
    }

    /// The events that lead from silence to this moment, which is `now`, in the order they apply.
    ///
    /// They happen now, with two exceptions that keep the time at which they happened: an instrument
    /// that is still turning into another one, which is as far on its way as that time says, and the
    /// opening of the long echo. The echo then repeats the notes to come. Its repeats of earlier
    /// ones are part of the sound: to hear them, begin before those notes.
    #[must_use]
    pub fn events(&self, now: SampleTime) -> Vec<TimedEvent> {
        let at = |time, event| TimedEvent { time, event };
        let mut events = Vec::new();
        events.extend(self.tempo.map(|tempo| at(now, Event::Tempo(tempo))));
        events.extend(self.harmony.map(|plan| at(now, Event::Harmony(plan))));
        events.extend(self.short_echo.map(|echo| at(now, Event::ShortEcho(echo))));
        for (element, players) in self.players.iter() {
            for (player, is_outgoing) in [(players.outgoing, true), (players.current, false)] {
                let its = |held: &&HeldNote| {
                    held.note.element == element && held.is_outgoing == is_outgoing
                };
                let mut notes = self.held.iter().filter(its).peekable();
                let is_growing = player.is_some_and(|player| player.growth(now).is_some());
                if is_outgoing && !is_growing && notes.peek().is_none() {
                    continue;
                }
                let gives = player.map(|instrument| instrument.events(element, now));
                events.extend(gives.into_iter().flatten());
                events.extend(notes.map(|held| at(now, Event::NoteOn(held.note))));
            }
        }
        if let Some(phrase) = self.phrase {
            let (element, repeats) = (phrase.element, phrase.repeats);
            let opens = LongEcho::Opens { element, repeats };
            events.push(at(phrase.opened, Event::LongEcho(opens)));
            let closes = at(now, Event::LongEcho(LongEcho::Closes));
            events.extend((!phrase.is_open).then_some(closes));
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

    /// What a sound that begins at this moment starts with: of the held notes, only those that sound
    /// for a long time by nature. Those of the other elements belong to the moment they were played
    /// in.
    #[must_use]
    pub fn without_short_notes(&self) -> Self {
        let mut playing = self.clone();
        playing.held.retain(|held| match held.note.element {
            Element::Noise
            | Element::TunedNoise
            | Element::Drone
            | Element::Pads
            | Element::Bass => true,
            Element::Bells | Element::Leads | Element::Percussion => false,
        });
        playing
    }

    /// Takes in an event.
    pub(crate) fn follow(&mut self, timed: &TimedEvent) {
        match timed.event {
            Event::Tempo(tempo) => self.tempo = Some(tempo),
            Event::Harmony(plan) => self.harmony = Some(plan),
            Event::Instrument {
                element,
                instrument,
                gradual,
            } => {
                let players = &mut self.players[element];
                let before = players.current;
                if gradual {
                    players.current = Some(Instrument {
                        id: instrument,
                        grown_from: before.map(|before| (before.id, timed.time)),
                    });
                    return;
                }
                let returning = players.outgoing.filter(|other| other.id == instrument);
                *players = Players {
                    current: returning.or(Some(Instrument {
                        id: instrument,
                        grown_from: None,
                    })),
                    outgoing: before,
                };
                self.held.retain_mut(|held| {
                    if held.note.element != element {
                        return true;
                    }
                    held.is_outgoing = !held.is_outgoing;
                    held.is_outgoing || returning.is_some()
                });
            }
            Event::NoteOn(note) => self.held.push(HeldNote {
                note,
                is_outgoing: false,
            }),
            Event::NoteOff { id, .. } => self.held.retain(|held| held.note.id != id),
            Event::ShortEcho(echo) => self.short_echo = Some(echo),
            Event::LongEcho(LongEcho::Opens { element, repeats }) => {
                self.phrase = Some(Phrase {
                    opened: timed.time,
                    element,
                    repeats,
                    is_open: true,
                });
            }
            Event::LongEcho(LongEcho::Closes) => {
                if let Some(phrase) = &mut self.phrase {
                    phrase.is_open = false;
                }
            }
            Event::LongEcho(LongEcho::Ends) => self.phrase = None,
        }
    }
}

impl Instrument {
    /// The instrument that is still turning into this one, and when that began.
    fn growth(self, now: SampleTime) -> Option<(InstrumentId, SampleTime)> {
        self.grown_from.filter(|(_, since)| now < *since + MORPH)
    }

    /// What gives this instrument to an element.
    fn events(self, element: Element, now: SampleTime) -> impl Iterator<Item = TimedEvent> {
        let turn = |time, instrument, gradual| TimedEvent {
            time,
            event: Event::Instrument {
                element,
                instrument,
                gradual,
            },
        };
        let growing = self.growth(now);
        let first = growing.map_or(self.id, |(before, _)| before);
        let growth = growing.map(|(_, since)| turn(since, self.id, true));
        [turn(now, first, false)].into_iter().chain(growth)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        event::{NoteId, Velocity},
        harmony::Pitch,
        time::seconds,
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

    /// The moment that the tests look at.
    const NOW: SampleTime = SampleTime(seconds(100));

    /// What is in force once these have happened now.
    fn after(events: &[Event]) -> Playing {
        let events = events.iter().map(|&event| TimedEvent { time: NOW, event });
        followed(events)
    }

    fn followed(events: impl IntoIterator<Item = TimedEvent>) -> Playing {
        let mut playing = Playing::default();
        for timed in events {
            playing.follow(&timed);
        }
        playing
    }

    /// The events of a moment at which everything happens now.
    fn events(playing: &Playing) -> Vec<Event> {
        let events = playing.events(NOW).into_iter();
        events
            .map(|timed| {
                assert_eq!(timed.time, NOW);
                timed.event
            })
            .collect()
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
        assert_eq!(events(&playing), expected);
        let releases: Vec<_> = playing.releases().collect();
        assert_eq!(releases, [note_off(2, Element::Drone)]);
    }

    #[test]
    fn held_note_keeps_the_instrument_it_was_played_on_until_a_third_one_comes() {
        let element = Element::Drone;
        let instruments = InstrumentSet::all_for(element).iter();
        let changes = instruments.zip(0..3).map(|(instrument, id)| {
            let change = Event::Instrument {
                element,
                instrument,
                gradual: false,
            };
            [change, note_on(id, element)]
        });
        let changes: Vec<_> = changes.collect();
        for length in 1..=3 {
            let heard = changes[..length].concat();
            let left = heard[heard.len().saturating_sub(4)..].to_vec();
            assert_eq!(events(&after(&heard)), left);
        }
    }

    #[test]
    fn instrument_that_turns_into_another_keeps_its_notes_and_its_progress() {
        let element = Element::Drone;
        let at = |second, event| TimedEvent {
            time: SampleTime(seconds(second)),
            event,
        };
        let change = |instrument, gradual| Event::Instrument {
            element,
            instrument,
            gradual,
        };
        let reed = change(InstrumentId::SoftReed, false);
        let metal = change(InstrumentId::BowedMetal, false);
        let analogue = change(InstrumentId::WarmAnalogue, true);
        let playing = followed([
            at(1, reed),
            at(2, note_on(1, element)),
            at(3, metal),
            at(4, note_on(2, element)),
            at(5, analogue),
            at(6, note_on(3, element)),
        ]);
        let mut expected = vec![
            at(100, reed),
            at(100, note_on(1, element)),
            at(100, metal),
            at(5, analogue),
            at(100, note_on(2, element)),
            at(100, note_on(3, element)),
        ];
        assert_eq!(playing.events(NOW), expected);

        // For a moment, another one plays. The one that comes back is still on its way.
        let mut interrupted = playing.clone();
        interrupted.follow(&at(7, reed));
        interrupted.follow(&at(8, note_on(4, element)));
        interrupted.follow(&at(9, change(InstrumentId::WarmAnalogue, false)));
        let mut both = expected.clone();
        both.insert(2, at(100, note_on(4, element)));
        assert_eq!(interrupted.events(NOW), both);

        let arrived = SampleTime(seconds(5) + MORPH);
        let there = change(InstrumentId::WarmAnalogue, false);
        expected.splice(2..4, [at(0, there)]);
        let expected = expected.into_iter().map(|timed| timed.event);
        let events = playing.events(arrived).into_iter();
        assert!(events.map(|timed| timed.event).eq(expected));
    }

    #[test]
    fn long_echo_opens_as_of_then_until_it_ends() {
        let at = |second, change| TimedEvent {
            time: SampleTime(seconds(second)),
            event: Event::LongEcho(change),
        };
        let opens = LongEcho::Opens {
            element: Element::Bells,
            repeats: Repeats {
                delay: 480_000,
                count: 2,
            },
        };
        let events = |changes: &[TimedEvent]| followed(changes.iter().copied()).events(NOW);
        let [opened, closed] = [at(80, opens), at(90, LongEcho::Closes)];
        assert_eq!(events(&[opened]), [opened]);
        assert_eq!(
            events(&[opened, closed]),
            [opened, at(100, LongEcho::Closes)]
        );
        assert_eq!(events(&[opened, closed, at(95, LongEcho::Ends)]), []);
    }

    #[test]
    fn bells_leads_and_percussion_are_the_short_notes() {
        let all = Element::ALL.map(|element| note_on(element as u32, element));
        let kept = after(&all).without_short_notes();
        assert_eq!(events(&kept), all[..5]);
    }
}
