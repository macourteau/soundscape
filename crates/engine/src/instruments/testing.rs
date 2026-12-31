//! Plays instruments on their own.

use std::sync::LazyLock;

use super::{AnyInstrument, InstrumentId, Profile};
use crate::{
    audio::{BLOCK, Rate, SAMPLE_RATE, StereoBlock},
    dsp::WAVES,
    element::Element,
    event::{Note, NoteId, Velocity},
    harmony::Pitch,
    music::Music,
    test_sound::Recording,
};

/// An instrument with everything it needs to be played.
#[derive(Clone)]
pub(super) struct Player {
    pub(super) instrument: AnyInstrument,
    pub(super) profile: Profile,
    pub(super) music: Music,
    element: Element,
    /// Notes get other numbers in every take, and with them other phases.
    pub(super) take: u32,
}

impl Player {
    pub(super) fn new(id: InstrumentId) -> Self {
        // As an engine does before it plays.
        LazyLock::force(&WAVES);
        let definition = id.definition();
        Self {
            instrument: id.build().expect("its method is in this crate"),
            profile: definition.profile,
            music: Music::default(),
            element: definition.element,
            take: 0,
        }
    }

    pub(super) fn at_rate(mut self, rate: Rate) -> Self {
        self.music.rate = rate;
        self
    }

    /// Starts a note at velocity 100, named after its pitch.
    pub(super) fn press(&mut self, pitch: u8) {
        self.strike(pitch, 100);
    }

    /// Starts a note of some velocity, named after its pitch.
    pub(super) fn strike(&mut self, pitch: u8, velocity: u8) {
        let note = Note {
            id: self.name(pitch),
            element: self.element,
            pitch: Pitch(pitch),
            velocity: Velocity(velocity),
        };
        let instrument = self.instrument.get_mut();
        instrument.note_on(note, &self.profile, &self.music);
    }

    pub(super) fn release(&mut self, pitch: u8) {
        let id = self.name(pitch);
        self.instrument.get_mut().note_off(id);
    }

    fn name(&self, pitch: u8) -> NoteId {
        NoteId(u32::from(pitch) + 128 * self.take)
    }

    /// Renders whole blocks for about this many seconds.
    pub(super) fn play(&mut self, seconds: f32) -> Recording {
        let mut heard = Recording::default();
        for _ in 0..(seconds * SAMPLE_RATE as f32) as usize / BLOCK {
            let mut block = StereoBlock::SILENCE;
            let samples = self.music.rate.block(self.music.transport.time());
            block.silence(samples);
            let out = block.slice_mut(0..samples, BLOCK);
            let instrument = self.instrument.get_mut();
            instrument.render(&self.profile, &self.music, out);
            self.music.transport = self.music.transport.after_block();
            heard.left.extend(block.left);
            heard.right.extend(block.right);
        }
        heard
    }

    pub(super) fn is_silent(&self) -> bool {
        self.instrument.get().is_silent()
    }
}
