//! Repeats of a whole phrase, bars later.

use std::array;

use serde::{Deserialize, Serialize};

use super::Effect;
use crate::{
    audio::{SAMPLE_RATE, StereoBlock},
    dsp::{Compact, LOW_RATE, LowRate, ease},
    echo::Repeats,
    music::Music,
    time::SampleTime,
};

/// Samples in one frame of the memory.
const FRAME: usize = (SAMPLE_RATE / LOW_RATE) as usize;

/// Frames of memory. In one channel and at a low rate, because it is long and the repeats are dark.
const CAPACITY: usize = Repeats::REACH as usize / FRAME;

/// Frames in which it falls silent when the repeats are no longer wanted.
const FADE: u32 = Repeats::FADE / FRAME as u32;

/// Settings of [`EffectSettings::LongEcho`](super::EffectSettings::LongEcho).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LongEchoSettings {
    /// Level of the first repeat, the second and so on.
    pub levels: [f32; Repeats::MOST],
    /// Seconds by which the effects ahead of this one make the sound late.
    pub late: f32,
}

impl LongEchoSettings {
    /// Frames by which a repeat leaves the memory early, so that it is heard on time in spite of
    /// the effects ahead and the conversion of the rate.
    fn early(&self) -> usize {
        let converted = LowRate::LATENCY as f32 / SAMPLE_RATE as f32;
        ((self.late + converted) * LOW_RATE as f32).round() as usize
    }
}

/// The effect.
///
/// It has no feedback: every repeat is read from the memory at its own distance, so there are
/// exactly as many as the composer asked for, and silence after the last one. While no phrase is
/// repeated, it rests and costs nothing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LongEcho {
    settings: LongEchoSettings,
    rate: LowRate,
    /// Written in a circle.
    memory: Vec<Compact>,
    position: usize,
    /// The phrase being repeated, and when the echo opened for it.
    phrase: Option<(SampleTime, Repeats)>,
    /// Frames that remain of the fade at the end.
    fade: u32,
}

impl LongEcho {
    pub(super) fn new(settings: LongEchoSettings) -> Self {
        Self {
            settings,
            rate: LowRate::default(),
            memory: vec![Compact::default(); CAPACITY],
            position: 0,
            phrase: None,
            fade: FADE,
        }
    }

    /// Forgets the phrase before, which has faded, and starts to listen to another one.
    fn open(&mut self, phrase: (SampleTime, Repeats)) {
        self.rate = LowRate::default();
        self.memory.fill(Compact::default());
        self.phrase = Some(phrase);
        self.fade = FADE;
    }
}

impl Effect for LongEcho {
    fn process(
        &mut self,
        music: &Music,
        _sidechain: Option<&StereoBlock>,
        audio: &mut StereoBlock,
    ) {
        if let Some(phrase) = music.long_echo
            && self.phrase != Some(phrase)
        {
            self.open(phrase);
        }
        let Some((_, repeats)) = self.phrase else {
            audio.clear();
            return;
        };
        let ends = music.long_echo.is_none();
        // Rounded once for each repeat, so that later ones are not further off.
        let distance = |number| (number * repeats.delay as usize + FRAME / 2) / FRAME;
        let early = self.settings.early();
        let levels = &self.settings.levels[..usize::from(repeats.count)];

        let mut sound = array::from_fn(|i| f32::midpoint(audio.left[i], audio.right[i]));
        self.rate.process(&mut sound, |frame| {
            // Read before writing, because the longest distance is the whole memory.
            let repeats = levels.iter().zip(1..).map(|(level, number)| {
                let index = self.position + CAPACITY + early - distance(number);
                level * f32::from(self.memory[index % CAPACITY])
            });
            let heard: f32 = repeats.sum();
            self.memory[self.position] = frame.into();
            self.position = (self.position + 1) % CAPACITY;
            if ends {
                self.fade = self.fade.saturating_sub(1);
            }
            heard * ease(self.fade as f32 / FADE as f32)
        });
        audio.left = sound.into();
        audio.right = sound.into();
        if self.fade == 0 {
            self.phrase = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::iter;

    use super::*;
    use crate::{
        audio::BLOCK,
        test_sound::{Recording, level_at, peak, sine},
    };

    const LEVELS: [f32; 3] = [1.0, 0.5, 0.25];
    const SECOND: usize = SAMPLE_RATE as usize;

    /// Samples in which the filters of the rate conversion ring before and after a sound.
    const FILTERS: usize = 200;

    /// Music in which the long echo opened at a time and repeats what it hears.
    fn repeating(opened: u64, seconds: u32, count: u8) -> Music {
        let delay = seconds * SAMPLE_RATE;
        Music {
            long_echo: Some((SampleTime(opened), Repeats { delay, count })),
            ..Music::default()
        }
    }

    fn echo() -> LongEcho {
        LongEcho::new(LongEchoSettings {
            levels: LEVELS,
            late: 0.0,
        })
    }

    /// Runs a sound through the echo, with silence behind it up to a length in seconds.
    fn heard(
        echo: &mut LongEcho,
        music: &Music,
        sound: impl Iterator<Item = StereoBlock>,
        seconds: usize,
    ) -> Recording {
        let mut heard = Recording::default();
        let silence = iter::repeat(StereoBlock::SILENCE);
        for mut block in sound.chain(silence).take(seconds * SECOND / BLOCK) {
            echo.process(music, None, &mut block);
            heard.left.extend(block.left);
            heard.right.extend(block.right);
        }
        heard
    }

    #[test]
    fn a_phrase_comes_back_as_often_as_asked_and_then_there_is_silence() {
        for (seconds, count) in [(4, 3), (16, 2), (32, 1), (8, 1)] {
            let music = repeating(0, seconds, count);
            let distance = seconds as usize * SECOND;
            let count = usize::from(count);
            let length = seconds as usize * (count + 1) + 34;
            let heard = heard(&mut echo(), &music, sine(700.0, 2.0), length);
            assert_eq!(heard.left, heard.right);
            for number in 1..=count {
                let silence = if number > 1 { 2 * SECOND + FILTERS } else { 0 };
                let pause =
                    &heard.left[(number - 1) * distance + silence..number * distance - FILTERS];
                assert!(peak(pause) <= 0.0, "before repeat {number}");
                let repeat = &heard.left[number * distance..][..2 * SECOND];
                let level = level_at(repeat, 700.0);
                let expected = f64::from(20.0 * LEVELS[number - 1].log10());
                assert!((level - expected).abs() < 0.2, "{number}: {level} dB");
            }
            let end = count * distance + 2 * SECOND + FILTERS;
            assert!(peak(&heard.left[end..]) <= 0.0);
        }
    }

    #[test]
    fn a_repeat_is_on_time() {
        let heard = heard(&mut echo(), &repeating(0, 4, 1), sine(700.0, 2.0), 7);
        // Whole cycles later, it is the same tone.
        let expected = Recording::of(sine(700.0, 2.0)).between(0.5, 1.5);
        let repeat = heard.between(4.5, 5.5);
        let apart = repeat.left.iter().zip(&expected.left).map(|(a, b)| a - b);
        let apart: Vec<_> = apart.collect();
        assert!(peak(&apart) < 0.12, "{}", peak(&apart));
    }

    #[test]
    fn a_fading_sound_leaves_no_noise_behind() {
        // From full scale to -140 dB in seven seconds.
        let bell = sine(700.0, 7.0).enumerate().map(|(index, mut block)| {
            for (i, sample) in block.left.iter_mut().enumerate() {
                let time = (index * BLOCK + i) as f32 / SAMPLE_RATE as f32;
                *sample *= 0.1_f32.powf(time);
            }
            block.right.clone_from(&block.left);
            block
        });
        let heard = heard(&mut echo(), &repeating(0, 8, 1), bell, 24);
        let second = |number: usize| &heard.left[(8 + number) * SECOND..][..SECOND];
        for number in 0..5 {
            let level = level_at(second(number), 700.0);
            // Steps that are too coarse would add other tones.
            for overtone in [1_900.0, 2_100.0, 3_500.0] {
                let noise = level_at(second(number), overtone);
                assert!(noise < level - 45.0, "{number}: {noise} dB at {level} dB");
            }
        }
        assert!(peak(second(9)) <= 0.0);
    }

    #[test]
    fn rests_until_it_opens_and_forgets_the_phrase_before() {
        let mut echo = echo();
        let rests = heard(&mut echo, &Music::default(), sine(700.0, 3.0), 20);
        assert!(rests.peak() <= 0.0);
        let first = heard(&mut echo, &repeating(1, 4, 1), sine(700.0, 3.0), 3);
        assert!(first.peak() <= 0.0);
        let second = heard(&mut echo, &repeating(2, 8, 2), iter::empty(), 20);
        assert!(second.peak() <= 0.0);
    }

    #[test]
    fn opens_without_a_click_as_soon_as_it_has_faded() {
        let mut echo = echo();
        let before = heard(&mut echo, &repeating(0, 4, 3), sine(700.0, 6.0), 6);
        let before = before.between(5.0, 6.0);
        let usual = before.sharpest_bend();
        let fade = Repeats::FADE as usize / SECOND;
        let fading = heard(&mut echo, &Music::default(), iter::empty(), fade);
        let next = heard(&mut echo, &repeating(8, 4, 1), sine(700.0, 3.0), 3);
        assert!(next.peak() <= 0.0);
        assert!(before.then(fading).then(next).sharpest_bend() < usual * 1.02);
    }

    #[test]
    fn falls_silent_without_a_click_when_it_ends() {
        let mut echo = echo();
        let before = heard(&mut echo, &repeating(0, 4, 3), sine(700.0, 6.0), 6);
        let before = before.between(5.0, 6.0);
        let usual = before.sharpest_bend();
        let both = before.then(heard(&mut echo, &Music::default(), iter::empty(), 6));
        assert!(both.sharpest_bend() < usual * 1.02);
        assert!(both.between(1.0, 1.2).peak() > 0.9, "no sudden cut");
        assert!(both.between(3.1, 7.0).peak() <= 0.0);
    }
}
