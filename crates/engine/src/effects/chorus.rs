//! Slow stereo movement: copies of the sound whose delays drift against each other.

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use super::Effect;
use crate::{
    audio::{BLOCK, SAMPLE_RATE, StereoBlock},
    music::Music,
};

/// Settings of [`EffectSettings::Chorus`](super::EffectSettings::Chorus).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChorusSettings {
    /// Cycles of movement per second, up to 1. Faster movement would sound like a voice.
    pub rate: f32,
    /// How far the delays move, in milliseconds, up to 4. The pitch moves with rate times depth:
    /// by 5 cents at 0.15 Hz and 3 ms.
    pub depth: f32,
}

/// The delay the copies of one channel move around, in milliseconds. They differ so that the
/// copies never coincide for long.
const CENTERS: [f64; 2] = [7.0, 12.0];

/// Frames of memory: enough for the longest delay, one block and the interpolation.
const CAPACITY: usize = 1024;

/// The effect.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chorus {
    settings: ChorusSettings,
    /// Position in the movement, from 0 to 1.
    phase: f64,
    /// Both channels, each written in a circle.
    memory: [Vec<f32>; 2],
    position: usize,
}

impl Chorus {
    pub(super) fn new(settings: ChorusSettings) -> Self {
        Self {
            settings,
            phase: 0.0,
            memory: [(); 2].map(|()| vec![0.0; CAPACITY]),
            position: 0,
        }
    }

    /// Delay in samples of one copy, at a position in the movement. The four copies are a quarter
    /// of a cycle apart, those of one channel half a cycle.
    fn delay(&self, channel: usize, copy: usize, phase: f64) -> f64 {
        let offset = 0.25 * channel as f64 + 0.5 * copy as f64;
        let swing = ((phase + offset) * TAU).sin() * f64::from(self.settings.depth);
        (CENTERS[copy] + swing) * f64::from(SAMPLE_RATE) / 1000.0
    }
}

impl Effect for Chorus {
    fn process(&mut self, _music: &Music, audio: &mut StereoBlock) {
        let step = f64::from(self.settings.rate) * BLOCK as f64 / f64::from(SAMPLE_RATE);
        let next_phase = (self.phase + step).fract();
        let channels = [&mut audio.left, &mut audio.right];
        for (c, samples) in channels.into_iter().enumerate() {
            let start = self.position;
            self.memory[c][start..start + BLOCK].copy_from_slice(samples);
            samples.fill(0.0);
            for copy in 0..CENTERS.len() {
                // Over one block, a straight line follows the slow movement closely enough.
                let from = self.delay(c, copy, self.phase);
                let slope = (self.delay(c, copy, next_phase) - from) / BLOCK as f64;
                for (i, sample) in samples.iter_mut().enumerate() {
                    let behind = from + slope * i as f64;
                    let at = (start + i + CAPACITY) as f64 - behind;
                    *sample += read(&self.memory[c], at) / CENTERS.len() as f32;
                }
            }
        }
        self.phase = next_phase;
        self.position = (self.position + BLOCK) % CAPACITY;
    }
}

/// The value between two samples of a circular memory, on a cubic curve through four of them.
fn read(memory: &[f32], at: f64) -> f32 {
    let index = at as usize;
    let share = (at - index as f64) as f32;
    let [before, from, to, after] =
        [0, 1, 2, 3].map(|k| memory[(index + k + CAPACITY - 1) % CAPACITY]);
    let slope = (to - before) * 0.5;
    let bend = before - 2.5 * from + 2.0 * to - 0.5 * after;
    let twist = (after - before) * 0.5 + (from - to) * 1.5;
    ((twist * share + bend) * share + slope) * share + from
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        effects::EffectSettings,
        test_sound::{level_at, noise, run, sine, steepest_step},
    };

    const GENTLE: EffectSettings = EffectSettings::Chorus(ChorusSettings {
        rate: 0.15,
        depth: 3.0,
    });

    #[test]
    fn spreads_mono_sound_evenly() {
        let heard = run(GENTLE, noise(0.1, 10.0));
        let power = |samples: &[f32]| samples.iter().map(|s| s * s).sum::<f32>();
        let product: f32 = heard
            .left
            .iter()
            .zip(&heard.right)
            .map(|(l, r)| l * r)
            .sum();
        let (left, right) = (power(&heard.left), power(&heard.right));
        assert!((product / (left * right).sqrt()).abs() < 0.5);
        assert!((left / right - 1.0).abs() < 0.1);
    }

    #[test]
    fn moves_the_pitch_by_a_few_cents_without_steps() {
        let heard = run(GENTLE, sine(1_000.0, 20.0));
        // A second is long enough to tell tones 2 Hz apart. 5 cents at 1 kHz are 3 Hz.
        for second in heard.left[48_000..].as_chunks::<48_000>().0 {
            assert!(level_at(second, 1_010.0).max(level_at(second, 990.0)) < -30.0);
        }
        assert!(steepest_step(&heard.left) < 1.1 * std::f32::consts::TAU / 48.0);
    }

    #[test]
    fn stays_inside_its_memory_at_extreme_settings() {
        let settings = ChorusSettings {
            rate: 1.0,
            depth: 4.0,
        };
        let chorus = Chorus::new(settings);
        for step in 0..100 {
            for (channel, copy) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let delay = chorus.delay(channel, copy, f64::from(step) / 100.0);
                assert!((2.0..=(CAPACITY - BLOCK - 2) as f64).contains(&delay));
            }
        }
        assert!(run(EffectSettings::Chorus(settings), noise(1.0, 5.0)).peak() < 1.5);
    }
}
