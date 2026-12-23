//! Plays instruments on their own and measures what comes out.

use std::f64::consts::TAU;

use super::{AnyInstrument, InstrumentId, Profile};
use crate::{
    audio::{BLOCK, SAMPLE_RATE, StereoBlock},
    element::Element,
    event::{Note, NoteId, Velocity},
    harmony::Pitch,
    music::Music,
};

/// An instrument with everything it needs to be played.
#[derive(Clone)]
pub(super) struct Player {
    pub(super) instrument: AnyInstrument,
    pub(super) profile: Profile,
    pub(super) music: Music,
    element: Element,
}

impl Player {
    pub(super) fn new(id: InstrumentId) -> Self {
        let definition = id.definition();
        Self {
            instrument: id.build(),
            profile: definition.profile,
            music: Music::default(),
            element: definition.element,
        }
    }

    /// Starts a note at velocity 100, named after its pitch.
    pub(super) fn press(&mut self, pitch: u8) {
        self.strike(pitch, 100);
    }

    /// Starts a note of some velocity, named after its pitch.
    pub(super) fn strike(&mut self, pitch: u8, velocity: u8) {
        let note = Note {
            id: NoteId(pitch.into()),
            element: self.element,
            pitch: Pitch(pitch),
            velocity: Velocity(velocity),
        };
        let instrument = self.instrument.get_mut();
        instrument.note_on(note, &self.profile, &self.music);
    }

    pub(super) fn release(&mut self, pitch: u8) {
        self.instrument.get_mut().note_off(NoteId(pitch.into()));
    }

    /// Renders whole blocks for about this many seconds.
    pub(super) fn play(&mut self, seconds: f32) -> Recording {
        let mut heard = Recording::default();
        for _ in 0..(seconds * SAMPLE_RATE as f32) as usize / BLOCK {
            let mut block = StereoBlock::SILENCE;
            let out = block.slice_mut(0..BLOCK);
            let instrument = self.instrument.get_mut();
            instrument.render(&self.profile, &self.music, out);
            self.music.time = self.music.time + BLOCK as u64;
            heard.left.extend(block.left);
            heard.right.extend(block.right);
        }
        heard
    }

    pub(super) fn is_silent(&self) -> bool {
        self.instrument.get().is_silent()
    }
}

/// What an instrument played.
#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct Recording {
    pub(super) left: Vec<f32>,
    pub(super) right: Vec<f32>,
}

impl Recording {
    pub(super) fn peak(&self) -> f32 {
        let samples = self.left.iter().chain(&self.right);
        samples.fold(0.0, |peak, sample| peak.max(sample.abs()))
    }

    /// Largest change from one sample to the next.
    pub(super) fn steepest(&self) -> f32 {
        let pairs = self.left.windows(2).chain(self.right.windows(2));
        pairs.fold(0.0, |steepest, pair| {
            steepest.max((pair[1] - pair[0]).abs())
        })
    }

    /// The sharpest bend between neighbouring samples. It shows a click that is too weak to be
    /// steep.
    pub(super) fn sharpest_bend(&self) -> f32 {
        let triples = self.left.windows(3).chain(self.right.windows(3));
        triples.fold(0.0, |bend, s| bend.max((s[0] - 2.0 * s[1] + s[2]).abs()))
    }

    /// The same with the sides exchanged, for measuring the right one.
    pub(super) fn swapped(&self) -> Self {
        Self {
            left: self.right.clone(),
            right: self.left.clone(),
        }
    }

    /// Share of the left side's energy that lies between two frequencies, in decibels.
    pub(super) fn share(&self, low: f64, high: f64) -> f32 {
        let resolution = f64::from(SAMPLE_RATE) / self.left.len() as f64;
        let bins = ((high - low) / resolution) as usize;
        let band = (0..bins).map(|bin| self.amplitude(low + bin as f64 * resolution).powi(2) / 3.0);
        let all = self.left.iter().map(|s| s * s).sum::<f32>() / self.left.len() as f32;
        10.0 * (band.sum::<f32>() / all).log10()
    }

    /// This recording with another one straight after it.
    pub(super) fn then(mut self, next: Self) -> Self {
        self.left.extend(next.left);
        self.right.extend(next.right);
        self
    }

    /// The part from one second to another.
    pub(super) fn between(&self, start: f32, end: f32) -> Self {
        let [start, end] = [start, end].map(|time| (time * SAMPLE_RATE as f32) as usize);
        Self {
            left: self.left[start..end].to_vec(),
            right: self.right[start..end].to_vec(),
        }
    }

    /// Depth of the strongest regular change of level at 2 to 8 times per second, as a share of the
    /// level itself. Tones closer than about 60 Hz to each other would disturb it.
    pub(super) fn tremble(&self) -> f64 {
        const RATE: usize = 32;
        let window = SAMPLE_RATE as usize / RATE;
        let power = |chunk: &[f32]| chunk.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>();
        let levels: Vec<_> = self.left.chunks_exact(window).map(power).collect();
        let mean = levels.iter().sum::<f64>() / levels.len() as f64;
        let depth = |hertz: f64| {
            let (mut cos, mut sin) = (0.0, 0.0);
            for (index, level) in levels.iter().enumerate() {
                let hann = 1.0 - (TAU * index as f64 / levels.len() as f64).cos();
                let angle = TAU * hertz * index as f64 / RATE as f64;
                cos += (level / mean - 1.0) * hann * angle.cos();
                sin += (level / mean - 1.0) * hann * angle.sin();
            }
            // Half, because the level is the root of the power.
            cos.hypot(sin) / levels.len() as f64
        };
        (20..=80)
            .map(|tenths| depth(f64::from(tenths) / 10.0))
            .fold(0.0, f64::max)
    }

    /// Amplitude of one frequency on the left, averaged over the whole recording.
    pub(super) fn amplitude(&self, hertz: f64) -> f32 {
        let step = TAU * hertz / f64::from(SAMPLE_RATE);
        let count = self.left.len() as f64;
        let mut sum = (0.0, 0.0);
        for (index, &sample) in self.left.iter().enumerate() {
            let window = 1.0 - (TAU * index as f64 / count).cos();
            let (sin, cos) = (step * index as f64).sin_cos();
            sum.0 += f64::from(sample) * window * cos;
            sum.1 += f64::from(sample) * window * sin;
        }
        (2.0 * sum.0.hypot(sum.1) / count) as f32
    }

    /// Loudness in LUFS over the whole recording, without gates (ITU-R BS.1770).
    pub(super) fn loudness(&self) -> f32 {
        let power = |samples: &[f32]| {
            let mut treble = Biquad::new(
                [1.535_124_9, -2.691_696_2, 1.198_392_8],
                [-1.690_659_3, 0.732_480_8],
            );
            let mut high_pass = Biquad::new([1.0, -2.0, 1.0], [-1.990_047_5, 0.990_072_3]);
            let weighted = samples
                .iter()
                .map(|&sample| high_pass.next(treble.next(sample.into())));
            weighted.map(|sample| sample * sample).sum::<f64>() / samples.len() as f64
        };
        let power = power(&self.left) + power(&self.right);
        (10.0 * power.log10() - 0.691) as f32
    }
}

struct Biquad {
    ahead: [f64; 3],
    back: [f64; 2],
    state: [f64; 2],
}

impl Biquad {
    const fn new(ahead: [f64; 3], back: [f64; 2]) -> Self {
        Self {
            ahead,
            back,
            state: [0.0; 2],
        }
    }

    fn next(&mut self, input: f64) -> f64 {
        let output = self.ahead[0] * input + self.state[0];
        self.state[0] = self.ahead[1] * input - self.back[0] * output + self.state[1];
        self.state[1] = self.ahead[2] * input - self.back[1] * output;
        output
    }
}
