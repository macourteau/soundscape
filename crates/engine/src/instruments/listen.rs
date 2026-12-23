//! Plays instruments in tests and measures what they sound like.

use std::f64::consts::TAU;

use super::{AnyInstrument, InstrumentId, Profile};
use crate::{
    audio::{BLOCK, SAMPLE_RATE, StereoBlock},
    event::{Note, NoteId, Velocity},
    harmony::Pitch,
    music::Music,
};

/// An instrument on its own.
#[derive(Clone)]
pub(super) struct Player {
    pub(super) id: InstrumentId,
    pub(super) instrument: AnyInstrument,
    pub(super) profile: Profile,
    pub(super) music: Music,
}

impl Player {
    pub(super) fn new(id: InstrumentId) -> Self {
        Self {
            id,
            instrument: id.build(),
            profile: id.definition().profile,
            music: Music::default(),
        }
    }

    pub(super) fn start(&mut self, id: u32, pitch: u8, velocity: u8) {
        let note = Note {
            id: NoteId(id),
            element: self.id.definition().element,
            pitch: Pitch(pitch),
            velocity: Velocity(velocity),
        };
        let instrument = self.instrument.get_mut();
        instrument.note_on(note, &self.profile, &self.music);
    }

    pub(super) fn release(&mut self, id: u32) {
        self.instrument.get_mut().note_off(NoteId(id));
    }

    /// Plays on for some time, in whole blocks.
    pub(super) fn listen(&mut self, seconds: f64) -> Heard {
        let blocks = (seconds * f64::from(SAMPLE_RATE)) as usize / BLOCK;
        let mut heard = Heard::default();
        for _ in 0..blocks {
            let mut block = StereoBlock::SILENCE;
            let instrument = self.instrument.get_mut();
            instrument.render(&self.profile, &self.music, block.slice_mut(0..BLOCK));
            self.music.time = self.music.time + BLOCK as u64;
            heard.left.extend(block.left);
            heard.right.extend(block.right);
        }
        heard
    }

    pub(super) fn is_silent(&self) -> bool {
        self.instrument.get().is_silent()
    }

    /// Continues from a snapshot of itself.
    pub(super) fn restore(&mut self) {
        let state = postcard::to_allocvec(&self.instrument).expect("the state can be written");
        self.instrument = postcard::from_bytes(&state).expect("the state can be read");
    }

    pub(super) fn state_size(&self) -> usize {
        let state = postcard::to_allocvec(&self.instrument).expect("the state can be written");
        state.len()
    }
}

/// A recording.
#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct Heard {
    pub(super) left: Vec<f32>,
    pub(super) right: Vec<f32>,
}

impl Heard {
    pub(super) fn peak(&self) -> f32 {
        let both = self.left.iter().chain(&self.right);
        both.fold(0.0, |peak, sample| peak.max(sample.abs()))
    }

    /// The sharpest bend between neighbouring samples. A click shows as a value far above that of
    /// the sound around it.
    pub(super) fn sharpest_bend(&self) -> f32 {
        let bends = |side: &[f32]| {
            let bend = |w: &[f32]| (w[0] - 2.0 * w[1] + w[2]).abs();
            side.windows(3).map(bend).fold(0.0, f32::max)
        };
        bends(&self.left).max(bends(&self.right))
    }

    /// Strength of one frequency in the left channel: the peak of a sine that lasts throughout.
    pub(super) fn strength(&self, hertz: f64) -> f64 {
        strength(&self.left, hertz)
    }

    /// The same for the right channel.
    pub(super) fn strength_right(&self, hertz: f64) -> f64 {
        strength(&self.right, hertz)
    }

    /// Share of the energy that lies between two frequencies, in decibels.
    pub(super) fn share(&self, low: f64, high: f64) -> f64 {
        let resolution = f64::from(SAMPLE_RATE) / self.left.len() as f64;
        let bins = ((high - low) / resolution) as usize;
        let band: f64 = (0..bins)
            .map(|bin| self.strength(low + bin as f64 * resolution).powi(2) / 3.0)
            .sum();
        let power = |s: &f32| f64::from(s * s);
        let all: f64 = self.left.iter().map(power).sum::<f64>() / self.left.len() as f64;
        10.0 * (band / all).log10()
    }
}

fn strength(samples: &[f32], hertz: f64) -> f64 {
    let step = 1.0 / samples.len() as f64;
    let (x, y) = samples.iter().enumerate().fold((0.0, 0.0), |sum, (i, s)| {
        // A window keeps the neighbouring frequencies out.
        let window = 1.0 - (i as f64 * step * TAU).cos();
        let angle = i as f64 * hertz / f64::from(SAMPLE_RATE) * TAU;
        let sample = f64::from(*s) * window;
        (sum.0 + sample * angle.cos(), sum.1 + sample * angle.sin())
    });
    2.0 * step * x.hypot(y)
}
