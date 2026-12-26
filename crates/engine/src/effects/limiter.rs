//! The last gain, with a safety net against overload.

use serde::{Deserialize, Serialize};

use super::Effect;
use crate::{
    audio::{BLOCK, Gain, Rate, SAMPLE_RATE, StereoBlock},
    dsp::StereoDelay,
    music::Music,
};

/// Settings of [`EffectSettings::Limiter`](super::EffectSettings::Limiter).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LimiterSettings {
    /// The gain that all sound gets before its peaks are measured.
    pub boost: f32,
    /// The largest sample value that comes out.
    pub ceiling: f32,
    /// Seconds until the level has almost returned after a peak.
    pub release: f32,
}

/// Blocks by which the sound is delayed, so that the gain can fall before a peak arrives: 5 ms.
const AHEAD: usize = 2;

/// Ticks by which the sound is delayed.
pub(super) const LATENCY: usize = AHEAD * BLOCK;

/// The effect.
///
/// Both channels share one gain, so the image does not move. The gain is chosen where blocks meet
/// and runs in a straight line between them. Sound that stays below the ceiling only gets the
/// boost.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Limiter {
    settings: LimiterSettings,
    /// The sound still to be heard.
    waiting: StereoDelay,
    /// The gain each waiting block needs to stay below the ceiling, oldest first.
    needed: [f32; AHEAD],
    /// The gain at the end of the block heard last, without the boost.
    gain: f32,
}

impl Limiter {
    pub(super) fn new(settings: LimiterSettings, rate: Rate) -> Self {
        Self {
            settings,
            waiting: StereoDelay::new(rate.samples(LATENCY)),
            needed: [1.0; AHEAD],
            gain: 1.0,
        }
    }

    /// The gain at the end of the block heard now, which is the start of the one after it.
    fn next_gain(&self, newest: f32) -> f32 {
        let blocks = self.settings.release / 4.6 * SAMPLE_RATE as f32 / BLOCK as f32;
        let released = self.gain + (1.0 - self.gain) * (1.0 - (-1.0 / blocks).exp());
        // The block after next only has to be ready for by the end of the next one, so half of
        // that distance is enough now.
        let halfway = f32::midpoint(self.gain, newest);
        let [current, next] = self.needed;
        let gain = released.min(current).min(next).min(halfway.max(newest));
        if gain > 1.0 - 1e-6 { 1.0 } else { gain }
    }
}

impl Effect for Limiter {
    fn process(
        &mut self,
        _music: &Music,
        _sidechain: Option<&StereoBlock>,
        audio: &mut StereoBlock,
    ) {
        let LimiterSettings { boost, ceiling, .. } = self.settings;
        let newest = (ceiling / (boost * audio.peak())).min(1.0);
        let limited = Gain {
            from: self.gain,
            to: self.next_gain(newest),
        };
        let gain = limited.times(Gain::constant(boost)).over(audio.left.len());
        self.waiting.process(audio);
        for (i, (left, right)) in audio.left.iter_mut().zip(&mut audio.right).enumerate() {
            *left *= gain(i);
            *right *= gain(i);
        }
        self.needed = [self.needed[1], newest];
        self.gain = limited.to;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        effects::EffectSettings,
        test_sound::{level_at, noise, run, scaled, sine, steepest_step},
    };

    const SETTINGS: EffectSettings = EffectSettings::Limiter(LimiterSettings {
        boost: 2.0,
        ceiling: 0.89,
        release: 1.0,
    });

    #[test]
    fn nothing_exceeds_the_ceiling() {
        // Every kind of start: from silence, from a quiet sound, and in the middle of a block.
        let quiet = || scaled(sine(200.0, 0.3), 0.25);
        for gain in [0.5, 2.0, 500.0] {
            let sound = quiet()
                .chain(scaled(sine(1_234.5, 0.5), gain))
                .chain(quiet())
                .chain(noise(gain, 0.5));
            let peak = run(SETTINGS, sound).peak();
            assert!((0.8..0.89 + 1e-6).contains(&peak), "{gain}: {peak}");
        }
    }

    #[test]
    fn sound_below_the_ceiling_only_gets_louder() {
        let sound: Vec<_> = noise(0.44, 0.5).collect();
        let louder: Vec<_> = sound
            .iter()
            .flat_map(|block| &block.left)
            .map(|sample| 2.0 * sample)
            .collect();
        let heard = run(SETTINGS, sound.into_iter());
        let late = AHEAD * BLOCK;
        assert_eq!(heard.left[late..], louder[..louder.len() - late]);
    }

    #[test]
    fn a_peak_lowers_the_level_smoothly_and_only_for_a_while() {
        let tone = || scaled(sine(100.0, 1.0), 0.4);
        let loud = scaled(sine(100.0, 0.5), 1.5);
        let heard = run(SETTINGS, tone().chain(loud).chain(tone()).chain(tone()));
        // A sine at the ceiling is the steepest sound here, so the gain adds no clicks.
        let limit = 0.89 * std::f32::consts::TAU * 100.0 / SAMPLE_RATE as f32;
        let after = &heard.left[SAMPLE_RATE as usize * 3 / 2 + AHEAD * BLOCK..];
        assert!(steepest_step(after) < 1.05 * limit);
        let level = |samples: &[f32]| level_at(samples, 100.0);
        assert!(level(&after[..4_800]) < level(&heard.left[4_800..9_600]) - 6.0);
        let end = &heard.left[heard.left.len() - 4_800..];
        assert!((level(end) - level(&heard.left[4_800..9_600])).abs() < 0.1);
    }

    #[test]
    fn steady_overload_stays_clean() {
        let heard = run(SETTINGS, scaled(sine(100.0, 3.0), 1.0));
        let steady = &heard.left[96_000..];
        for harmonic in [300.0, 500.0] {
            let distortion = level_at(steady, harmonic) - level_at(steady, 100.0);
            assert!(distortion < -40.0, "{harmonic}: {distortion}");
        }
    }
}
