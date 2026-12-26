//! Puts the lowest sound in the middle.

use serde::{Deserialize, Serialize};

use super::Effect;
use crate::{
    audio::{Rate, StereoBlock},
    dsp::{FLAT, StateVariable},
    music::Music,
};

/// Below this many hertz, both channels become the same.
const CROSSOVER: f32 = 120.0;

/// The effect. It takes the lows out of the difference between the channels and leaves what they
/// have in common alone.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonoBass {
    difference: [StateVariable; 2],
}

impl MonoBass {
    pub(super) fn new(rate: Rate) -> Self {
        Self {
            difference: [(); 2].map(|()| StateVariable::new(CROSSOVER, FLAT, rate)),
        }
    }
}

impl Effect for MonoBass {
    fn process(
        &mut self,
        _music: &Music,
        _sidechain: Option<&StereoBlock>,
        audio: &mut StereoBlock,
    ) {
        for (left, right) in audio.left.iter_mut().zip(&mut audio.right) {
            let middle = f32::midpoint(*left, *right);
            let side = (*left - *right) * 0.5;
            let stages = self.difference.iter_mut();
            let side = stages.fold(side, |side, stage| stage.high([side, 0.0])[0]);
            *left = middle + side;
            *right = middle - side;
        }
        self.difference.iter_mut().for_each(StateVariable::flush);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        effects::EffectSettings,
        test_sound::{level_at, run, sine},
    };

    /// Level of the difference between the channels, for a tone in the left channel only.
    fn difference_at(frequency: f64) -> f64 {
        let left_only = sine(frequency, 2.0).map(|mut block| {
            block.right = StereoBlock::SILENCE.right;
            block
        });
        let heard = run(EffectSettings::MonoBass, left_only);
        let channels = heard.left.iter().zip(&heard.right);
        let difference: Vec<_> = channels.map(|(left, right)| left - right).collect();
        level_at(&difference[48_000..], frequency)
    }

    #[test]
    fn narrows_only_the_lows() {
        assert!(difference_at(50.0) < -28.0);
        assert!(difference_at(80.0) < -14.0);
        assert!(difference_at(400.0) > -0.2);
    }

    #[test]
    fn leaves_mono_sound_unchanged() {
        let heard = run(EffectSettings::MonoBass, sine(50.0, 1.0));
        assert_eq!(heard.left, heard.right);
        assert!(level_at(&heard.left, 50.0).abs() < 0.01);
    }
}
