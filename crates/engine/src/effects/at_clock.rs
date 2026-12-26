//! Runs effects at the rate of the clock when the sound has another one.

use serde::{Deserialize, Serialize};

use super::{Effect, EffectChain, SlotSettings};
use crate::{
    audio::{Rate, StereoBlock},
    dsp::Resampler,
    music::Music,
};

/// A chain of effects between two converters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AtClock {
    chain: EffectChain,
    there: Resampler,
    back: Resampler,
}

impl AtClock {
    pub(super) fn new(settings: &[SlotSettings], rate: Rate) -> Self {
        Self {
            chain: EffectChain::new(settings, Rate::CLOCK),
            there: Resampler::new(rate, Rate::CLOCK),
            back: Resampler::new(Rate::CLOCK, rate),
        }
    }

    /// Samples by which the converters make the sound late.
    pub(super) fn latency(rate: Rate) -> usize {
        2 * Resampler::latency(rate)
    }
}

impl Effect for AtClock {
    fn process(&mut self, music: &Music, audio: &mut StereoBlock) {
        let start = music.transport.time();
        let mut converted = StereoBlock::SILENCE;
        self.there.process(start, audio, &mut converted);
        self.chain.process(music, &mut converted);
        self.back.process(start, &converted, audio);
    }
}
