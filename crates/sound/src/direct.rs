//! Plays instruments without a graph, to compare with.

use soundscape_engine::{
    Music, Transport,
    audio::{BLOCK, StereoBlock, StereoMut},
    chance::Chance,
    element::Element,
    event::{Event, TimedEvent},
    harmony::Pitch,
    instruments::{InstrumentId, LiveInstrument, MORPH, Turn},
    time::SampleTime,
};

use crate::{clock::Clock, player::STEP};

/// One instrument, played block by block as the engine does it, and cut where control steps end as
/// well, where they cut the sound of a node.
#[derive(Debug)]
pub(crate) struct Direct {
    id: InstrumentId,
    element: Element,
    instrument: LiveInstrument,
    /// What it was before, and when it began to turn into what it is.
    turns: Option<(InstrumentId, SampleTime)>,
    pub(crate) music: Music,
    clock: Clock,
    last: Option<Pitch>,
}

/// The instruments that can play here, those whose method the engine has.
pub(crate) fn own() -> impl Iterator<Item = InstrumentId> {
    let every = InstrumentId::ALL.into_iter();
    every.filter(|id| id.build().is_some())
}

impl Direct {
    pub(crate) fn new(id: InstrumentId, clock: Clock, chance: Chance) -> Self {
        Self {
            id,
            element: id.definition().element,
            instrument: LiveInstrument::new(id).expect("one of the engine's"),
            turns: None,
            music: Music {
                rate: clock.rate(),
                chance,
                ..Music::default()
            },
            clock,
            last: None,
        }
    }

    pub(crate) fn is_silent(&self) -> bool {
        self.instrument.is_silent()
    }

    /// The sound of the block that begins here. Of the events, it takes its own.
    pub(crate) fn block(
        &mut self,
        start: Transport,
        events: &[TimedEvent],
        brightness: f32,
    ) -> StereoBlock {
        let rate = self.music.rate;
        let (first, end) = (start.time(), start.time() + BLOCK as u64);
        let mut block = StereoBlock::SILENCE;
        block.silence(rate.block(first));
        let place = |time| (rate.sample(time) - rate.sample(first)) as usize;

        // An instrument begins to turn at the start of a block.
        for timed in events {
            if let Event::Instrument {
                element,
                instrument,
                gradual: true,
            } = timed.event
                && element == self.element
            {
                self.turns = Some((std::mem::replace(&mut self.id, instrument), timed.time));
            }
        }
        let (id, turns) = (self.id, self.turns);
        self.instrument.tune(self.music.chance, first, |time| {
            turns.map_or(Turn::none(id), |(from, since)| Turn {
                from,
                into: id,
                progress: (time.0.saturating_sub(since.0) as f32 / MORPH as f32).min(1.0),
            })
        });

        let mut events = events.iter().peekable();
        let mut from = first;
        while from < end {
            self.music.transport = start.at(from);
            while let Some(timed) = events.next_if(|timed| timed.time <= from) {
                self.hear(&timed.event, brightness);
            }
            let step = (self.clock.sample(from) + 1).next_multiple_of(STEP as u64);
            let to = end.min(self.clock.tick(step));
            let to = events.peek().map_or(to, |timed| timed.time.min(to));
            let part = place(from)..place(to);
            let out = StereoMut {
                left: &mut block.left[part.clone()],
                right: &mut block.right[part],
                ticks: (to - from) as usize,
            };
            self.instrument.render(brightness, &self.music, out);
            from = to;
        }
        block
    }

    fn hear(&mut self, event: &Event, brightness: f32) {
        match *event {
            Event::Harmony(plan) => self.music.harmony = plan,
            Event::NoteOff { element, id } if element == self.element => {
                self.instrument.note_off(id);
            }
            Event::NoteOn(note) if note.element == self.element => {
                let is_one_player = note.element.is_one_player();
                if is_one_player {
                    let is_repeated = self.last.replace(note.pitch) == Some(note.pitch);
                    let seconds = self.instrument.room_for_note(is_repeated);
                    self.instrument.give_way(seconds);
                }
                self.instrument.note_on(note, brightness, &self.music);
                if is_one_player {
                    self.instrument.accent();
                }
            }
            _ => {}
        }
    }
}

/// How far a sound is from what it should be, in decibels of its level. Both are pairs of channels.
pub(crate) fn difference(sound: &[Vec<f32>; 2], expected: &[Vec<f32>; 2]) -> f64 {
    let power = |sound: &mut dyn Iterator<Item = f32>| -> f64 {
        sound.map(|sample| f64::from(sample).powi(2)).sum()
    };
    let loud = power(&mut expected.iter().flatten().copied());
    assert!(loud > 1e-3, "it plays: {loud}");
    let pairs = sound.iter().zip(expected);
    let apart = pairs.flat_map(|(sound, expected)| {
        assert_eq!(sound.len(), expected.len());
        sound.iter().zip(expected).map(|(a, b)| a - b)
    });
    10.0 * (power(&mut { apart }) / loud).log10()
}
