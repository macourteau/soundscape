//! Dark repeats in time with the beat, which can alternate between left and right.

use serde::{Deserialize, Serialize};

use super::Effect;
use crate::{
    audio::{StereoBlock, flush},
    dsp::{Compact, HALF_BLOCK, HALF_RATE, HalfRate},
    music::Music,
    time::Tempo,
};

/// The most frames between two repeats: one beat at the slowest tempo, which is 2 seconds. The
/// memory runs at half rate, because it takes much of a snapshot and the echo is dark anyway.
const LONGEST: usize = 60_000 * HALF_RATE as usize / Tempo::MIN.milli_bpm() as usize;

/// Step of the low-pass stages: each repeat loses what lies above about 2.5 kHz.
const DARKENING: f32 = 0.48;

/// Frames by which the two low-pass stages make every repeat late.
const FILTERED: usize = (2.0 * (1.0 - DARKENING) / DARKENING + 0.5) as usize;

/// Frames by which the conversion of the rate makes what is heard late.
const CONVERTED: usize = HalfRate::LATENCY / 2;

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
    /// How far repeats lean to the left and to the right in turn: one side is louder by this share
    /// and the other quieter. At 0 every repeat stays where the sound was. Much more than 0.3 tires
    /// on headphones.
    pub lean: f32,
}

/// The length of a note, longest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteValue {
    /// Two beats.
    Half,
    /// One beat.
    Quarter,
    /// Three quarters of a beat.
    DottedEighth,
    /// Half a beat.
    Eighth,
}

impl NoteValue {
    const ALL: [Self; 4] = [Self::Half, Self::Quarter, Self::DottedEighth, Self::Eighth];

    pub(crate) const fn beats(self) -> f64 {
        match self {
            Self::Half => 2.0,
            Self::Quarter => 1.0,
            Self::DottedEighth => 0.75,
            Self::Eighth => 0.5,
        }
    }

    /// Seconds from one repeat to the next.
    pub(crate) fn seconds(self, tempo: Tempo) -> f64 {
        self.frames(tempo) as f64 / f64::from(HALF_RATE)
    }

    /// Frames in this value, or in the longest shorter one that fits the memory.
    fn frames(self, tempo: Tempo) -> usize {
        let beat = tempo.samples_per_beat() / 2.0;
        Self::ALL[self as usize..]
            .iter()
            .map(|value| (beat * value.beats()).round() as usize)
            .find(|&frames| frames <= LONGEST)
            .expect("one beat fits at every tempo")
    }
}

/// The effect.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Echo {
    settings: EchoSettings,
    rate: HalfRate,
    /// Stereo frames, written in a circle.
    memory: Vec<[Compact; 2]>,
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
        let capacity = settings.interval.frames(Tempo::MIN);
        Self {
            settings,
            rate: HalfRate::default(),
            memory: vec![Default::default(); capacity],
            position: 0,
            distance: capacity,
            incoming: None,
            low_pass: [[0.0; 2]; 2],
        }
    }

    /// Takes one frame and returns the repeat heard with it.
    ///
    /// Both the repeats that are heard and those that are repeated again leave the memory early, by
    /// as much as they are late in the end. A tone that makes whole cycles from one repeat to the
    /// next then meets all of its repeats in step: see [`Music::in_step`].
    fn next(&mut self, dry: [f32; 2]) -> [f32; 2] {
        let heard = self.repeat(FILTERED + CONVERTED);
        let wet = self.repeat(FILTERED);
        if let Some((incoming, remaining)) = self.incoming {
            if remaining > 1 {
                self.incoming = Some((incoming, remaining - 1));
            } else {
                self.distance = incoming;
                self.incoming = None;
            }
        }
        let EchoSettings { feedback, lean, .. } = self.settings;
        let leaning = f32::midpoint(dry[0], dry[1]) * lean;
        let dry = [dry[0] + leaning, dry[1] - leaning];
        for c in 0..2 {
            let [first, second] = &mut self.low_pass[c];
            // Repeats that alternate come back on the other side.
            let back = if lean > 0.0 { wet[1 - c] } else { wet[c] };
            let input = dry[c] + back * feedback;
            *first = flush(*first + (input - *first) * DARKENING);
            *second = flush(*second + (*first - *second) * DARKENING);
            self.memory[self.position][c] = (*second).into();
        }
        self.position = (self.position + 1) % self.memory.len();
        heard
    }

    /// The repeat that is due some frames from now.
    fn repeat(&self, early: usize) -> [f32; 2] {
        let old = self.read(self.distance - early);
        let Some((incoming, remaining)) = self.incoming else {
            return old;
        };
        let share = 1.0 - remaining as f32 / CROSSFADE as f32;
        let new = self.read(incoming - early);
        [0, 1].map(|c| old[c] + (new[c] - old[c]) * share)
    }

    /// The frame written `distance` frames ago.
    fn read(&self, distance: usize) -> [f32; 2] {
        let capacity = self.memory.len();
        self.memory[(self.position + capacity - distance) % capacity].map(f32::from)
    }
}

impl Effect for Echo {
    fn process(&mut self, music: &Music, _sidechain: &StereoBlock, audio: &mut StereoBlock) {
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
        audio::{BLOCK, Gain},
        echo::ShortEcho,
        test_sound::{Recording, level_at, noise, peak, scaled, sine},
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
        leaning_echo(interval, 0.0, music)
    }

    fn leaning_echo(interval: NoteValue, lean: f32, music: &Music) -> Echo {
        let mut echo = Echo::new(EchoSettings {
            interval,
            feedback: FEEDBACK,
            lean,
        });
        for mut silence in sine(0.0, 1.1) {
            echo.process(music, &StereoBlock::SILENCE, &mut silence);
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
                left: [level; BLOCK].into(),
                right: [level; BLOCK].into(),
            };
            echo.process(&music, &StereoBlock::SILENCE, &mut audio);
            audio.peak()
        });
        peaks.collect()
    }

    #[test]
    fn repeats_one_beat_apart_and_softer_each_time() {
        for tempo in [Tempo::MIN, Tempo::from_bpm(60), Tempo::MAX] {
            let beat = tempo.samples_per_beat() as usize / BLOCK;
            let heard = repeats(NoteValue::Quarter, tempo, beat * 2 + 3);
            let around = |block: usize| heard[block - 1..block + 2].iter().copied();
            let [first, second] = [beat, beat * 2].map(|block| around(block).fold(0.0, f32::max));
            // The filters of the rate conversion ring a little ahead of the sound.
            assert!(
                heard[..beat - 1].iter().all(|&peak| peak < 1e-3),
                "{tempo:?}"
            );
            assert!((0.8..1.1).contains(&first), "{tempo:?}: {first}");
            assert!((0.3..0.6).contains(&second), "{tempo:?}: {second}");
        }
    }

    #[test]
    fn repeats_add_to_a_tone_that_still_sounds() {
        for (short_echo, lean) in [(ShortEcho::Steady, 0.0), (ShortEcho::PingPong, 0.3)] {
            for (bpm, near) in [(46, 300.0), (60, 700.0), (76, 1_200.0), (120, 2_000.0)] {
                let music = Music {
                    short_echo,
                    ..at(Tempo::from_bpm(bpm))
                };
                let interval = short_echo.interval();
                let tone = music.in_step(near);
                let mut echo = leaning_echo(interval, lean, &music);
                let mut both = Recording::default();
                let seconds = interval.seconds(music.transport.tempo());
                for dry in sine(tone, 5.0 * seconds) {
                    let mut wet = dry.clone();
                    echo.process(&music, &dry, &mut wet);
                    wet.add(&dry, Gain::constant(1.0));
                    both.push(&wet);
                }
                // With no repeat, with one and so on.
                let levels = [0.0, 1.0, 2.0, 3.0].map(|number| {
                    let start = (number + 0.2) * seconds as f32;
                    let heard = both.between(start, start + 0.7 * seconds as f32);
                    [&heard, &heard.mono(), &heard.swapped()].map(|side| level_at(&side.left, tone))
                });
                for pair in levels.windows(2) {
                    let steps = [0, 1, 2].map(|side| pair[1][side] - pair[0][side]);
                    let holds = steps.iter().all(|&step| step > -0.5);
                    assert!(holds, "{bpm}, {tone} Hz: {levels:.1?}");
                }
                let first = [0, 1, 2].map(|side| levels[1][side] - levels[0][side]);
                assert!(first.iter().all(|&step| step > 3.0), "{tone} Hz: {first:?}");
            }
        }
    }

    #[test]
    fn an_interval_above_two_seconds_becomes_the_next_shorter_one() {
        for (interval, bpm, seconds) in [
            (NoteValue::Half, 60, 2.0),
            (NoteValue::Half, 59, 60.0 / 59.0),
            (NoteValue::Quarter, 30, 2.0),
            (NoteValue::DottedEighth, 30, 1.5),
            (NoteValue::Eighth, 30, 1.0),
        ] {
            let frames = interval.frames(Tempo::from_bpm(bpm));
            let expected = (seconds * f64::from(HALF_RATE)).round() as usize;
            assert_eq!(frames, expected, "{interval:?} at {bpm}");
        }
    }

    /// Runs a sound through an echo.
    fn heard(
        echo: &mut Echo,
        music: &Music,
        sound: impl Iterator<Item = StereoBlock>,
    ) -> Recording {
        let mut heard = Recording::default();
        for mut block in sound {
            echo.process(music, &StereoBlock::SILENCE, &mut block);
            heard.left.extend(block.left);
            heard.right.extend(block.right);
        }
        heard
    }

    #[test]
    fn repeats_lean_to_both_sides_in_turn_or_stay_in_place() {
        // How much louder the left side is, in decibels, for the first three repeats.
        let leans = |lean, left_only: bool| {
            let music = at(Tempo::from_bpm(60));
            let click = sine(500.0, 0.3).map(move |mut block| {
                if left_only {
                    block.right.fill(0.0);
                }
                block
            });
            let mut echo = leaning_echo(NoteValue::Quarter, lean, &music);
            let heard = heard(&mut echo, &music, click.chain(sine(0.0, 4.0)));
            [1.0, 2.0, 3.0].map(|second| {
                let repeat = heard.between(second, second + 0.4);
                20.0 * (peak(&repeat.left).max(1e-9) / peak(&repeat.right).max(1e-9)).log10()
            })
        };
        assert!(leans(0.0, false).iter().all(|lean| lean.abs() < 0.01));
        assert!(leans(0.0, true).iter().all(|&lean| lean > 60.0));
        let centre = leans(0.3, false);
        for (lean, expected) in centre.iter().zip([5.38, -5.38, 5.38]) {
            assert!((lean - expected).abs() < 0.1, "{centre:?}");
        }
        let [first, second, third] = leans(0.3, true);
        assert!(first > 10.0 && second < -10.0 && third > 10.0);
    }

    /// The memory has coarser steps than the sound itself. They must not be heard, however quiet
    /// the sound is.
    #[test]
    fn memory_adds_no_noise() {
        let music = at(Tempo::from_bpm(60));
        for level in [1.0, 0.1, 0.001] {
            let sound = scaled(sine(700.0, 10.0), level);
            let heard = heard(&mut echo(NoteValue::Quarter, &music), &music, sound);
            let end = &heard.left[8 * 48_000..];
            let tone = level_at(end, 700.0);
            for hertz in [350.0, 1_400.0, 2_100.0, 3_500.0, 5_000.0] {
                let noise = level_at(end, hertz);
                assert!(
                    noise < tone - 60.0 && noise < -85.0,
                    "{hertz} Hz: {noise} dB at {tone} dB"
                );
            }
        }
    }

    #[test]
    fn every_repeat_is_darker() {
        let tempo = Tempo::MAX;
        let mut echo = echo(NoteValue::Quarter, &at(tempo));
        let click = noise(1.0, 0.1).chain(sine(0.0, 2.0));
        let heard: Vec<_> = click
            .flat_map(|mut block| {
                echo.process(&at(tempo), &StereoBlock::SILENCE, &mut block);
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
            echo.process(&at(Tempo::from_bpm(bpm)), &StereoBlock::SILENCE, &mut block);
            // The filters of the rate conversion can overshoot a little.
            assert!(block.peak() <= 1.5 / (1.0 - FEEDBACK));
        }
    }
}
