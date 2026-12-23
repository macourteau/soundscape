//! Dark repeats in time with the beat.

use serde::{Deserialize, Serialize};

use super::Effect;
use crate::{
    audio::{BLOCK, SAMPLE_RATE, StereoBlock, flush},
    music::Music,
    time::Tempo,
};

/// The memory runs at half the sample rate. The echo is darker than that anyway, and its memory
/// is the largest part of a snapshot.
const RATE: u32 = SAMPLE_RATE / 2;

/// Frames of memory: one beat at the slowest tempo.
const CAPACITY: usize = 60_000 * RATE as usize / Tempo::MIN.milli_bpm() as usize;

/// Share of each repeat that feeds the next.
const FEEDBACK: f32 = 0.45;

/// Step of the low-pass stages: each repeat loses what lies above about 2.5 kHz.
const DARKENING: f32 = 0.48;

/// Frames over which the sound moves to a new distance when the tempo changes.
const CROSSFADE: u32 = RATE / 10;

/// The effect.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Echo {
    /// Stereo frames, written in a circle.
    memory: Vec<[f32; 2]>,
    position: usize,
    /// Frames between a sound and its repeat.
    distance: usize,
    /// The distance being faded in, and the frames that remain until it is reached.
    incoming: Option<(usize, u32)>,
    /// Two low-pass stages per channel, ahead of the memory.
    low_pass: [[f32; 2]; 2],
    /// The repeat before the current one, for filling in the skipped samples.
    previous: [f32; 2],
}

impl Default for Echo {
    fn default() -> Self {
        Self {
            memory: vec![[0.0; 2]; CAPACITY],
            position: 0,
            distance: CAPACITY,
            incoming: None,
            low_pass: [[0.0; 2]; 2],
            previous: [0.0; 2],
        }
    }
}

impl Effect for Echo {
    fn process(&mut self, music: &Music, audio: &mut StereoBlock) {
        let beat = (music.tempo.samples_per_beat() / 2.0).round() as usize;
        if self.incoming.is_none() && beat != self.distance {
            self.incoming = Some((beat, CROSSFADE));
        }
        for at in (0..BLOCK).step_by(2) {
            let dry = [
                f32::midpoint(audio.left[at], audio.left[at + 1]),
                f32::midpoint(audio.right[at], audio.right[at + 1]),
            ];
            let wet = self.next(dry);
            audio.left[at] = f32::midpoint(self.previous[0], wet[0]);
            audio.right[at] = f32::midpoint(self.previous[1], wet[1]);
            audio.left[at + 1] = wet[0];
            audio.right[at + 1] = wet[1];
            self.previous = wet;
        }
    }
}

impl Echo {
    /// Takes one frame at the memory's rate and returns the repeat heard with it.
    fn next(&mut self, dry: [f32; 2]) -> [f32; 2] {
        let mut wet = self.read(self.distance);
        if let Some((distance, remaining)) = self.incoming {
            let share = 1.0 - remaining as f32 / CROSSFADE as f32;
            let new = self.read(distance);
            wet = [0, 1].map(|c| wet[c] + (new[c] - wet[c]) * share);
            if remaining > 1 {
                self.incoming = Some((distance, remaining - 1));
            } else {
                self.distance = distance;
                self.incoming = None;
            }
        }
        for c in 0..2 {
            let [first, second] = &mut self.low_pass[c];
            *first = flush(*first + (dry[c] + wet[c] * FEEDBACK - *first) * DARKENING);
            *second = flush(*second + (*first - *second) * DARKENING);
            self.memory[self.position][c] = *second;
        }
        self.position = (self.position + 1) % CAPACITY;
        wet
    }

    /// The frame written `distance` frames ago.
    fn read(&self, distance: usize) -> [f32; 2] {
        self.memory[(self.position + CAPACITY - distance) % CAPACITY]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(tempo: Tempo) -> Music {
        Music {
            tempo,
            ..Music::default()
        }
    }

    /// Feeds one loud block, then silence, and returns the peak of each block that comes out.
    fn repeats(echo: &mut Echo, music: &Music, blocks: usize) -> Vec<f32> {
        (0..blocks)
            .map(|index| {
                let level = if index == 0 { 1.0 } else { 0.0 };
                let mut audio = StereoBlock {
                    left: [level; BLOCK],
                    right: [level; BLOCK],
                };
                echo.process(music, &mut audio);
                audio.peak()
            })
            .collect()
    }

    #[test]
    fn repeats_one_beat_apart_and_softer_each_time() {
        for tempo in [Tempo::MIN, Tempo::from_bpm(60), Tempo::MAX] {
            let music = at(tempo);
            let beat = music.tempo.samples_per_beat() as usize / BLOCK;
            let mut echo = Echo::default();
            repeats(&mut echo, &music, CROSSFADE as usize * 2 / BLOCK + 2);
            // Let the block that settled the distance leave the memory first.
            echo.memory.fill([0.0; 2]);
            let heard = repeats(&mut echo, &music, beat * 2 + 3);

            let first = heard[beat].max(heard[beat + 1]);
            let second = heard[beat * 2].max(heard[beat * 2 + 1]);
            assert!(heard[..beat].iter().all(|&peak| peak < 1e-3), "{tempo:?}");
            assert!((0.8..1.1).contains(&first), "{tempo:?}: {first}");
            assert!((0.3..0.6).contains(&second), "{tempo:?}: {second}");
        }
    }

    #[test]
    fn stays_bounded_while_the_tempo_keeps_changing() {
        let mut echo = Echo::default();
        for step in 0..3_000 {
            let bpm = if step / 100 % 2 == 0 { 30 } else { 120 };
            let mut audio = StereoBlock {
                left: [1.0; BLOCK],
                right: [-1.0; BLOCK],
            };
            echo.process(&at(Tempo::from_bpm(bpm)), &mut audio);
            assert!(audio.peak() <= 1.0 / (1.0 - FEEDBACK));
        }
    }

    #[test]
    fn allocates_nothing_while_playing() {
        let mut echo = Echo::default();
        let mut audio = StereoBlock::SILENCE;
        let allocations =
            allocation_counter::measure(|| echo.process(&Music::default(), &mut audio));
        assert_eq!(allocations.count_total, 0);
    }
}
