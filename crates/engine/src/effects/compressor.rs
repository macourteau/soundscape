//! Evens out loud and quiet notes.

use serde::{Deserialize, Serialize};

use super::{Effect, amplitude};
use crate::{
    audio::{BLOCK, Gain, SAMPLE_RATE, StereoBlock, flush},
    dsp::LANES,
    music::Music,
};

/// Settings of [`EffectSettings::Compressor`](super::EffectSettings::Compressor).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CompressorSettings {
    /// The level in decibels above which sound is reduced. It is that of the sound that the effect
    /// listens to: the mean square of both channels, so a full-scale sine has -3. Tones below about
    /// 200 Hz read up to 3 dB higher, because a block is shorter than their cycle and the release
    /// holds its loudest part.
    pub threshold: f32,
    /// How many decibels more must come in for one more to come out, from 1.
    pub ratio: f32,
    /// Width in decibels of the bend around the threshold, above 0.
    pub knee: f32,
    /// Seconds until 63% of a reduction is reached.
    pub attack: f32,
    /// Seconds until 63% of a reduction is gone, not counting the attack.
    pub release: f32,
    /// How the part of a reduction that lasts moves. None leaves all of it to the release.
    pub lasting: Option<Lasting>,
    /// The largest reduction in decibels.
    pub most: f32,
    /// Decibels added to everything, also to sound that is not reduced.
    pub make_up: f32,
}

/// A slow stage in front of the release. It takes over what a lasting sound asks for and leaves only
/// the rest, such as a single stroke, to the release. The gain then recovers quickly after a stroke
/// and slowly after a loud passage.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Lasting {
    /// Seconds until it has taken over 63% of a reduction.
    pub rise: f32,
    /// Seconds until 63% of it is gone.
    pub fall: f32,
}

/// The effect.
///
/// Both channels share one gain, so the image does not move. It is chosen from the sound that the
/// effect listens to, once per block, and runs in a straight line in between. All smoothing is in decibels and
/// comes after the curve: a sound that only just passes the threshold is reduced as slowly as a
/// loud one.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Compressor {
    settings: CompressorSettings,
    /// The part of the reduction that lasts, in decibels.
    lasting: f32,
    /// What the level asks for beyond that. It rises at once and falls with the release.
    held: f32,
    /// The reduction that is heard, which follows with the attack.
    reduction: f32,
    /// The gain at the end of the block heard last.
    gain: f32,
}

impl Compressor {
    pub(crate) fn new(settings: CompressorSettings) -> Self {
        Self {
            settings,
            lasting: 0.0,
            held: 0.0,
            reduction: 0.0,
            gain: amplitude(settings.make_up),
        }
    }

    /// One that starts with the reduction that the make-up balances, as if it had been running for
    /// long. Its gain is 1 at first.
    pub(crate) fn settled(settings: CompressorSettings) -> Self {
        let reduction = settings.make_up;
        let (lasting, held) = match settings.lasting {
            Some(_) => (reduction, 0.0),
            None => (0.0, reduction),
        };
        Self {
            lasting,
            held,
            reduction,
            gain: 1.0,
            ..Self::new(settings)
        }
    }

    /// The reduction that is heard, in decibels.
    #[cfg(test)]
    pub(crate) const fn reduction(&self) -> f32 {
        self.reduction
    }

    /// Moves the reduction on by one block of this level. Without `goes_on`, the part that lasts
    /// stays as it is.
    fn follow(&mut self, level: f32, goes_on: bool) {
        let wanted = self.settings.reduction_at(level).min(self.settings.most);
        // Without the flush, silence would leave all three at denormal numbers.
        if let Some(Lasting { rise, fall }) = self.settings.lasting.filter(|_| goes_on) {
            let seconds = if wanted > self.lasting { rise } else { fall };
            self.lasting = flush(wanted + (self.lasting - wanted) * kept(seconds));
        }
        let rest = (wanted - self.lasting).max(0.0);
        self.held = flush(rest + (self.held - rest).max(0.0) * kept(self.settings.release));
        let target = (self.lasting + self.held).min(self.settings.most);
        let distance = self.reduction - target;
        self.reduction = flush(target + distance * kept(self.settings.attack));
    }

    /// The gain for the next block, for sound of this level in decibels. The level and the threshold
    /// may both be against anything.
    pub(crate) fn next_gain(&mut self, level: f32) -> Gain {
        self.follow(level, true);
        self.move_gain()
    }

    /// The same in a pause of the music, which is no reason to give up the part of the reduction that
    /// lasts. The tails then do not come up, and the next note does not start too loud.
    pub(crate) fn gain_in_pause(&mut self, level: f32) -> Gain {
        self.follow(level, false);
        self.move_gain()
    }

    fn move_gain(&mut self) -> Gain {
        let gain = Gain {
            from: self.gain,
            to: amplitude(self.settings.make_up - self.reduction),
        };
        self.gain = gain.to;
        gain
    }
}

impl CompressorSettings {
    /// The reduction of a steady sound of this level, both in decibels.
    fn reduction_at(&self, level: f32) -> f32 {
        let over = level - self.threshold;
        let into_knee = (over + self.knee / 2.0).clamp(0.0, self.knee);
        let above_knee = (over - self.knee / 2.0).max(0.0);
        let slope = 1.0 - 1.0 / self.ratio;
        slope * (into_knee * into_knee / (2.0 * self.knee) + above_knee)
    }
}

/// How much of a distance is left after one block, for a time constant in seconds.
pub(super) fn kept(seconds: f32) -> f32 {
    (-(BLOCK as f32) / (seconds * SAMPLE_RATE as f32)).exp()
}

/// The mean square of both channels.
pub(crate) fn mean_square(left: &[f32], right: &[f32]) -> f32 {
    // Side by side, because the compiler may not reorder a plain sum of floats.
    let mut sums = [0.0; LANES];
    for channel in [left, right] {
        // Few rates divide a block into whole groups.
        for group in channel.chunks(LANES) {
            for (sum, sample) in sums.iter_mut().zip(group) {
                *sum += sample * sample;
            }
        }
    }
    sums.iter().sum::<f32>() / (2 * left.len()) as f32
}

impl Effect for Compressor {
    fn process(
        &mut self,
        _music: &Music,
        sidechain: Option<&StereoBlock>,
        audio: &mut StereoBlock,
    ) {
        let heard = sidechain.unwrap_or(audio);
        // Silence has a level too, far below every threshold.
        let gain = self.next_gain(10.0 * (mean_square(&heard.left, &heard.right) + 1e-12).log10());
        audio.scale(gain);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        effects::EffectSettings,
        test_sound::{level_at, noise, run, scaled, sine},
    };

    const SETTINGS: CompressorSettings = CompressorSettings {
        threshold: -23.0,
        ratio: 2.0,
        knee: 8.0,
        attack: 0.02,
        release: 0.25,
        lasting: None,
        most: f32::INFINITY,
        make_up: 0.0,
    };

    /// A tone whose blocks all have the same power, because two cycles fill one.
    const EVEN: f64 = 750.0;

    /// A sine whose mean square is this many decibels.
    fn tone(frequency: f64, level: f32, seconds: f64) -> impl Iterator<Item = StereoBlock> {
        scaled(sine(frequency, seconds), amplitude(level + 3.0103))
    }

    /// The reduction after each block of a sound.
    fn reductions(
        compressor: &mut Compressor,
        sound: impl Iterator<Item = StereoBlock>,
    ) -> Vec<f32> {
        let after = sound.map(|mut block| {
            compressor.process(&Music::default(), None, &mut block);
            compressor.reduction
        });
        after.collect()
    }

    #[test]
    fn steady_sound_follows_the_curve() {
        let settings = CompressorSettings {
            make_up: 1.5,
            ..SETTINGS
        };
        // Below the knee, at its middle, at its end, and 12 dB over the threshold at 2:1.
        for (level, reduction) in [(-30.0, 0.0), (-23.0, 0.5), (-19.0, 2.0), (-11.0, 6.0)] {
            let effect = EffectSettings::Compressor(settings);
            let heard = run(effect, tone(EVEN, level, 1.0));
            let change = level_at(&heard.left[24_000..], EVEN) - f64::from(level + 3.0103);
            assert!((change + reduction - 1.5).abs() < 0.02, "{level}: {change}");
        }
    }

    #[test]
    fn a_lasting_reduction_goes_slowly_and_that_of_a_stroke_quickly() {
        let settings = CompressorSettings {
            lasting: Some(Lasting {
                rise: 1.5,
                fall: 12.0,
            }),
            release: 0.1,
            most: 5.0,
            ..SETTINGS
        };
        // What is left of the reduction a second after a loud sound of some length.
        let left = |seconds: f64| {
            let mut compressor = Compressor::new(settings);
            let loud = reductions(&mut compressor, tone(EVEN, -5.0, seconds));
            let most = loud.into_iter().fold(0.0, f32::max);
            assert!((4.5..=5.0).contains(&most), "{seconds} s: {most}");
            let after = reductions(&mut compressor, tone(EVEN, -40.0, 1.0));
            after[after.len() - 1]
        };
        let [stroke, passage] = [0.1, 10.0].map(left);
        assert!(stroke < 0.5, "{stroke}");
        assert!((4.0..5.0).contains(&passage), "{passage}");
    }

    #[test]
    fn quiet_sound_passes_unchanged() {
        // Its mean square is -29.6 dB, and the knee starts at -27.
        let sound = || noise(0.057, 0.5);
        let original: Vec<_> = sound().flat_map(|block| block.left).collect();
        assert_eq!(
            run(EffectSettings::Compressor(SETTINGS), sound()).left,
            original
        );
    }

    #[test]
    fn attack_and_release_take_the_time_that_is_set() {
        let mut compressor = Compressor::new(SETTINGS);
        let block = BLOCK as f32 / SAMPLE_RATE as f32;
        // The time at which a condition is first met.
        let time = |reductions: &[f32], met: &dyn Fn(f32) -> bool| {
            let blocks = reductions.iter().position(|&reduction| met(reduction));
            (blocks.expect("it is met") + 1) as f32 * block
        };
        let rise = reductions(&mut compressor, tone(EVEN, -11.0, 1.0));
        let attack = time(&rise, &|reduction| reduction > 6.0 * 0.632);
        assert!((attack - 0.02).abs() < block, "attack: {attack}");
        let fall = reductions(&mut compressor, tone(EVEN, -31.0, 1.0));
        let release = time(&fall, &|reduction| reduction < 6.0 * 0.368);
        assert!(
            (release - 0.27).abs() <= block,
            "attack and release: {release}"
        );
    }

    #[test]
    fn low_tones_are_reduced_alike_and_stay_clean() {
        let reduced = [41.0, 55.0, 82.0, 110.0].map(|frequency| {
            let sound = || tone(frequency, -14.0, 2.0);
            let steady = run(EffectSettings::Compressor(SETTINGS), sound());
            let steady = &steady.left[48_000..];
            let tone = level_at(steady, frequency);
            // The gain has a corner where blocks meet, 375 times per second.
            for other in [2.0 * frequency, 3.0 * frequency, 375.0 - frequency] {
                let distortion = level_at(steady, other) - tone;
                assert!(distortion < -60.0, "{other} at {frequency}: {distortion}");
            }
            *reductions(&mut Compressor::new(SETTINGS), sound())
                .last()
                .expect("a sound")
        });
        let [least, most] = [f32::min, f32::max]
            .map(|choose| reduced.into_iter().reduce(choose).expect("a reduction"));
        assert!(most - least < 0.6, "{reduced:?}");
    }

    #[test]
    fn either_side_lowers_both() {
        let hear = |left: f32, right: f32| {
            let sound = tone(EVEN, -8.0, 1.0).map(|mut block| {
                block.left.iter_mut().for_each(|sample| *sample *= left);
                block.right.iter_mut().for_each(|sample| *sample *= right);
                block
            });
            run(EffectSettings::Compressor(SETTINGS), sound)
        };
        let heard = hear(1.0, 0.25);
        assert!(heard.between(0.5, 0.9).peak() < 0.4);
        let scaled: Vec<_> = heard.left.iter().map(|sample| sample * 0.25).collect();
        assert_eq!(scaled, heard.right);
        assert_eq!(hear(0.25, 1.0), heard.swapped());
    }

    #[test]
    fn a_sudden_loud_sound_is_lowered_without_a_step() {
        // What comes out of a constant sound is the gain itself.
        let constant = StereoBlock {
            left: [1.0; BLOCK].into(),
            right: [1.0; BLOCK].into(),
        };
        let sound = std::iter::repeat_n(constant, 100);
        let gain = run(EffectSettings::Compressor(SETTINGS), sound);
        assert!(gain.left[12_799] < 0.3);
        assert!(gain.steepest() < 0.002, "{}", gain.steepest());
    }

    #[test]
    fn nothing_is_left_of_a_reduction_after_silence() {
        let mut compressor = Compressor::new(SETTINGS);
        reductions(&mut compressor, tone(EVEN, 0.0, 0.5));
        assert!(compressor.reduction > 11.0);
        // Longer than the numbers would take to become denormal.
        reductions(&mut compressor, sine(0.0, 30.0));
        assert_eq!([compressor.held, compressor.reduction], [0.0; 2]);
    }
}
