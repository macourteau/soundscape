//! Dark repeats in time with the beat.

use serde::{Deserialize, Serialize};

use super::Effect;
use crate::{
    audio::{StereoBlock, flush},
    dsp::{HALF_BLOCK, HALF_RATE, HalfRate},
    music::Music,
    time::Tempo,
};

/// Frames of memory: one beat at the slowest tempo, which is 2 seconds. It runs at half rate,
/// because it is the largest part of a snapshot and the echo is dark anyway.
const CAPACITY: usize = 60_000 * HALF_RATE as usize / Tempo::MIN.milli_bpm() as usize;

/// Step of the low-pass stages: each repeat loses what lies above about 2.5 kHz.
const DARKENING: f32 = 0.48;

/// Frames over which the sound moves to a new distance when the tempo changes: one second. A
/// gliding tempo causes one move after another, and shorter ones make a held note flutter.
const CROSSFADE: u32 = HALF_RATE;

/// Settings of [`EffectSettings::Echo`](super::EffectSettings::Echo).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EchoSettings {
    /// Time between repeats. At tempos where it lasts longer than 2 seconds, the next shorter
    /// value is used.
    pub interval: NoteValue,
    /// Share of each repeat that feeds the next, below 1.
    pub feedback: f32,
}

/// The length of a note, longest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteValue {
    /// Three beats.
    DottedHalf,
    /// Two beats.
    Half,
    /// One and a half beats.
    DottedQuarter,
    /// One beat.
    Quarter,
    /// Three quarters of a beat.
    DottedEighth,
    /// Half a beat.
    Eighth,
}

impl NoteValue {
    const ALL: [Self; 6] = [
        Self::DottedHalf,
        Self::Half,
        Self::DottedQuarter,
        Self::Quarter,
        Self::DottedEighth,
        Self::Eighth,
    ];

    const fn beats(self) -> f64 {
        match self {
            Self::DottedHalf => 3.0,
            Self::Half => 2.0,
            Self::DottedQuarter => 1.5,
            Self::Quarter => 1.0,
            Self::DottedEighth => 0.75,
            Self::Eighth => 0.5,
        }
    }

    /// Frames in this value, or in the longest shorter one that fits the memory.
    fn frames(self, tempo: Tempo) -> usize {
        let beat = tempo.samples_per_beat() / 2.0;
        Self::ALL[self as usize..]
            .iter()
            .map(|value| (beat * value.beats()).round() as usize)
            .find(|&frames| frames <= CAPACITY)
            .expect("one beat fits at every tempo")
    }
}

/// The effect.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Echo {
    settings: EchoSettings,
    rate: HalfRate,
    /// Stereo frames, written in a circle.
    memory: Vec<[f32; 2]>,
    position: usize,
    /// Frames between a sound and its repeat.
    distance: usize,
    /// The distance being faded in, and the frames that remain until it is reached.
    incoming: Option<(usize, u32)>,
    /// Two low-pass stages per channel, ahead of the memory.
    low_pass: [[f32; 2]; 2],
}

impl Echo {
    pub(super) fn new(settings: EchoSettings) -> Self {
        Self {
            settings,
            rate: HalfRate::default(),
            memory: vec![[0.0; 2]; CAPACITY],
            position: 0,
            distance: CAPACITY,
            incoming: None,
            low_pass: [[0.0; 2]; 2],
        }
    }

    /// Takes one frame and returns the repeat heard with it.
    fn next(&mut self, dry: [f32; 2]) -> [f32; 2] {
        let mut wet = self.read(self.distance);
        if let Some((incoming, remaining)) = self.incoming {
            let share = 1.0 - remaining as f32 / CROSSFADE as f32;
            let new = self.read(incoming);
            wet = [0, 1].map(|c| wet[c] + (new[c] - wet[c]) * share);
            if remaining > 1 {
                self.incoming = Some((incoming, remaining - 1));
            } else {
                self.distance = incoming;
                self.incoming = None;
            }
        }
        for c in 0..2 {
            let [first, second] = &mut self.low_pass[c];
            let input = dry[c] + wet[c] * self.settings.feedback;
            *first = flush(*first + (input - *first) * DARKENING);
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

impl Effect for Echo {
    fn process(&mut self, music: &Music, audio: &mut StereoBlock) {
        let wanted = self.settings.interval.frames(music.transport.tempo());
        if self.incoming.is_none() && wanted != self.distance {
            self.incoming = Some((wanted, CROSSFADE));
        }
        let mut half = self.rate.down(audio);
        for i in 0..HALF_BLOCK {
            [half[0][i], half[1][i]] = self.next([half[0][i], half[1][i]]);
        }
        self.rate.up(&half, audio);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        audio::BLOCK,
        test_sound::{level_at, noise, sine},
        transport::Transport,
    };

    const FEEDBACK: f32 = 0.45;

    fn at(tempo: Tempo) -> Music {
        Music {
            transport: Transport::start(tempo),
            ..Music::default()
        }
    }

    /// An echo that has moved to the distance for this tempo.
    fn echo(interval: NoteValue, music: &Music) -> Echo {
        let mut echo = Echo::new(EchoSettings {
            interval,
            feedback: FEEDBACK,
        });
        for mut silence in sine(0.0, 1.1) {
            echo.process(music, &mut silence);
        }
        echo
    }

    /// Feeds one loud block, then silence, and returns the peak of each block that comes out.
    fn repeats(interval: NoteValue, tempo: Tempo, blocks: usize) -> Vec<f32> {
        let music = at(tempo);
        let mut echo = echo(interval, &music);
        let peaks = (0..blocks).map(|index| {
            let level = if index == 0 { 1.0 } else { 0.0 };
            let mut audio = StereoBlock {
                left: [level; BLOCK],
                right: [level; BLOCK],
            };
            echo.process(&music, &mut audio);
            audio.peak()
        });
        peaks.collect()
    }

    #[test]
    fn repeats_one_beat_apart_and_softer_each_time() {
        for tempo in [Tempo::MIN, Tempo::from_bpm(60), Tempo::MAX] {
            let beat = tempo.samples_per_beat() as usize / BLOCK;
            let heard = repeats(NoteValue::Quarter, tempo, beat * 2 + 3);
            let first = heard[beat].max(heard[beat + 1]);
            let second = heard[beat * 2].max(heard[beat * 2 + 1]);
            assert!(heard[..beat].iter().all(|&peak| peak < 1e-3), "{tempo:?}");
            assert!((0.8..1.1).contains(&first), "{tempo:?}: {first}");
            assert!((0.3..0.6).contains(&second), "{tempo:?}: {second}");
        }
    }

    #[test]
    fn an_interval_above_two_seconds_becomes_the_next_shorter_one() {
        for (interval, bpm, seconds) in [
            (NoteValue::DottedQuarter, 45, 2.0),
            (NoteValue::DottedQuarter, 44, 60.0 / 44.0),
            (NoteValue::Half, 60, 2.0),
            (NoteValue::Half, 50, 1.8),
            (NoteValue::DottedHalf, 30, 2.0),
            (NoteValue::Eighth, 30, 1.0),
        ] {
            let frames = interval.frames(Tempo::from_bpm(bpm));
            let expected = (seconds * f64::from(HALF_RATE)).round() as usize;
            assert_eq!(frames, expected, "{interval:?} at {bpm}");
        }
    }

    #[test]
    fn every_repeat_is_darker() {
        let tempo = Tempo::MAX;
        let mut echo = echo(NoteValue::Quarter, &at(tempo));
        let click = noise(1.0, 0.1).chain(sine(0.0, 2.0));
        let heard: Vec<_> = click
            .flat_map(|mut block| {
                echo.process(&at(tempo), &mut block);
                block.left
            })
            .collect();
        let beat = tempo.samples_per_beat() as usize;
        // How much louder the lows are than the highs, over many frequencies of the noise.
        let tilt = |repeat: usize| {
            let sound = &heard[repeat * beat..][..6_000];
            let average = |start: f64| {
                let levels = (0..40).map(|i| level_at(sound, start + 25.0 * f64::from(i)));
                levels.sum::<f64>() / 40.0
            };
            average(300.0) - average(5_000.0)
        };
        let tilts = [1, 2, 3].map(tilt);
        assert!(tilts[0] > 9.0, "{tilts:?}");
        assert!(
            tilts[1] > tilts[0] + 9.0 && tilts[2] > tilts[1] + 9.0,
            "{tilts:?}"
        );
    }

    #[test]
    fn stays_bounded_while_the_tempo_keeps_changing() {
        let mut echo = echo(NoteValue::Quarter, &at(Tempo::MIN));
        for (step, mut block) in noise(1.0, 20.0).enumerate() {
            let bpm = if step / 600 % 2 == 0 { 30 } else { 120 };
            echo.process(&at(Tempo::from_bpm(bpm)), &mut block);
            // The filters of the rate conversion can overshoot a little.
            assert!(block.peak() <= 1.5 / (1.0 - FEEDBACK));
        }
    }
}
