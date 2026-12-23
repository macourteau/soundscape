//! A second-order low-pass or high-pass.

use serde::{Deserialize, Serialize};

use super::Effect;
use crate::{audio::StereoBlock, dsp::state_variable::StateVariable, music::Music};

/// Settings of [`EffectSettings::Filter`](super::EffectSettings::Filter).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FilterSettings {
    /// What the filter keeps.
    pub shape: FilterShape,
    /// Where it starts to act, in hertz, from 10 to 20000.
    pub cutoff: f32,
    /// Height of the peak at the cutoff, from 0.5 to 20. There is none up to 0.707.
    pub q: f32,
    /// Whether to filter twice, for 24 instead of 12 dB per octave.
    pub steep: bool,
}

/// What a filter keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilterShape {
    /// What lies below the cutoff.
    LowPass,
    /// What lies above the cutoff.
    HighPass,
}

/// The effect.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Filter {
    shape: FilterShape,
    stages: Vec<StateVariable>,
}

impl Filter {
    pub(super) fn new(settings: FilterSettings) -> Self {
        let stage = StateVariable::new(settings.cutoff, settings.q);
        Self {
            shape: settings.shape,
            stages: vec![stage; if settings.steep { 2 } else { 1 }],
        }
    }
}

impl Effect for Filter {
    fn process(&mut self, _music: &Music, audio: &mut StereoBlock) {
        for (left, right) in audio.left.iter_mut().zip(&mut audio.right) {
            for stage in &mut self.stages {
                let split = stage.split([*left, *right]);
                [*left, *right] = match self.shape {
                    FilterShape::LowPass => split.low,
                    FilterShape::HighPass => split.high,
                };
            }
        }
        self.stages.iter_mut().for_each(StateVariable::flush);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        dsp::state_variable::FLAT,
        effects::EffectSettings,
        test_sound::{level_at, noise, run, sine},
    };

    fn gain(settings: FilterSettings, frequency: f64) -> f64 {
        let heard = run(EffectSettings::Filter(settings), sine(frequency, 1.0));
        level_at(&heard.left[24_000..], frequency)
    }

    #[test]
    fn keeps_one_side_of_the_cutoff() {
        let filter = |shape| FilterSettings {
            shape,
            cutoff: 1_000.0,
            q: FLAT,
            steep: false,
        };
        // Second order: 3 dB down at the cutoff, then 12 dB per octave.
        for (shape, kept, cut) in [
            (FilterShape::LowPass, 100.0, 4_000.0),
            (FilterShape::HighPass, 10_000.0, 250.0),
        ] {
            assert!(gain(filter(shape), kept).abs() < 0.1);
            assert!((gain(filter(shape), 1_000.0) + 3.0).abs() < 0.1);
            assert!((-26.0..-23.0).contains(&gain(filter(shape), cut)));
        }
    }

    #[test]
    fn stays_bounded_at_extreme_settings_and_falls_silent() {
        for shape in [FilterShape::LowPass, FilterShape::HighPass] {
            for (cutoff, q) in [(10.0, 0.5), (10.0, 20.0), (20_000.0, 0.5), (20_000.0, 20.0)] {
                let settings = EffectSettings::Filter(FilterSettings {
                    shape,
                    cutoff,
                    q,
                    steep: true,
                });
                let heard = run(settings, noise(2.0, 1.0));
                // The peak at the cutoff applies twice.
                assert!(heard.peak() < 3.0 * q.max(1.0).powi(2), "{settings:?}");

                let mut filter = settings.build();
                let sound = noise(1.0, 1.0).chain(sine(0.0, 80.0));
                let last = sound.map(|mut block| {
                    filter.get_mut().process(&Music::default(), &mut block);
                    block.peak()
                });
                assert_eq!(last.last(), Some(0.0), "{settings:?}");
            }
        }
    }
}
