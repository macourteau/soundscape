//! What every part needs to play its notes in one block.

use serde::{Deserialize, Serialize};

use super::{cast::Cast, plan::Harmony};
use crate::{
    chance::Chance,
    element::Element,
    event::{Event, Note, NoteId, TimedEvent, Velocity},
    harmony::Pitch,
    instruments::InstrumentId,
    scenes::MusicalControls,
    time::SampleTime,
    transport::Transport,
};

/// A note that has started and not ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Held {
    pub(super) id: NoteId,
    pub(super) pitch: Pitch,
    pub(super) instrument: InstrumentId,
}

/// One block of music while it is written.
pub(super) struct Stage<'a> {
    /// The start of the block.
    pub(super) now: Transport,
    pub(super) controls: MusicalControls<'a>,
    pub(super) chance: Chance,
    pub(super) harmony: &'a Harmony,
    pub(super) cast: &'a Cast,
    /// The name of the next note.
    pub(super) next_note: &'a mut u32,
    pub(super) events: &'a mut Vec<TimedEvent>,
}

impl Stage<'_> {
    /// The instrument that plays an element's next note. None while the element is off or the
    /// engine has no instrument for it.
    pub(super) fn instrument(&self, element: Element) -> Option<InstrumentId> {
        self.cast.part(element).map(|part| part.instrument)
    }

    /// Whether an element can be heard.
    pub(super) fn plays(&self, element: Element) -> bool {
        self.instrument(element).is_some()
    }

    /// Starts a note, unless the element does not play.
    pub(super) fn start(
        &mut self,
        time: SampleTime,
        element: Element,
        pitch: Pitch,
        velocity: Velocity,
    ) -> Option<Held> {
        let instrument = self.instrument(element)?;
        let id = NoteId(*self.next_note);
        *self.next_note += 1;
        let note = Note {
            id,
            element,
            pitch,
            velocity,
        };
        self.emit(time, Event::NoteOn(note));
        Some(Held {
            id,
            pitch,
            instrument,
        })
    }

    pub(super) fn release(&mut self, time: SampleTime, element: Element, note: Held) {
        let id = note.id;
        self.emit(time, Event::NoteOff { element, id });
    }

    /// Adds an event after those of the same time. Parts are written one after the other, so
    /// their events arrive out of order.
    pub(super) fn emit(&mut self, time: SampleTime, event: Event) {
        let later = self.events.iter().rev();
        let later = later.take_while(|other| other.time > time).count();
        let index = self.events.len() - later;
        self.events.insert(index, TimedEvent { time, event });
    }
}
