//! Runs effects at the rate of the clock when the sound has another one.

use serde::{Deserialize, Serialize};

use super::{Effect, EffectChain, SlotSettings, total_latency};
use crate::{
    audio::{Rate, StereoBlock},
    dsp::{Resampler, StereoDelay},
    music::Music,
};

/// A chain of effects between two converters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AtClock {
    chain: EffectChain,
    there: Resampler,
    back: Resampler,
    /// What some of the slots listen to.
    sidechains: Vec<ConvertedSidechain>,
}

/// What a slot of the chain listens to, on its way through a converter.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ConvertedSidechain {
    slot: usize,
    there: Resampler,
    /// Waits as long as the effects before the slot make the sound late.
    align: StereoDelay,
    #[serde(skip)]
    sound: StereoBlock,
}

impl AtClock {
    pub(super) fn new(settings: &[SlotSettings], rate: Rate) -> Self {
        let listening = (0..settings.len()).filter(|&slot| settings[slot].is_listening());
        Self {
            chain: EffectChain::new(settings, Rate::CLOCK),
            there: Resampler::new(rate, Rate::CLOCK),
            back: Resampler::new(Rate::CLOCK, rate),
            sidechains: listening
                .map(|slot| ConvertedSidechain {
                    slot,
                    there: Resampler::new(rate, Rate::CLOCK),
                    align: StereoDelay::new(total_latency(&settings[..slot], Rate::CLOCK)),
                    sound: StereoBlock::SILENCE,
                })
                .collect(),
        }
    }

    pub(super) fn start_block(&mut self, samples: usize) {
        for sidechain in &mut self.sidechains {
            sidechain.sound.silence(samples);
        }
    }

    /// What a slot of the chain listens to in this block, before it is converted.
    pub(super) fn sidechain_mut(&mut self, slot: usize) -> Option<&mut StereoBlock> {
        let mut sidechains = self.sidechains.iter_mut();
        let sidechain = sidechains.find(|sidechain| sidechain.slot == slot)?;
        Some(&mut sidechain.sound)
    }

    /// Samples by which the converters make the sound late.
    pub(super) fn latency(rate: Rate) -> usize {
        2 * Resampler::latency(rate)
    }
}

impl Effect for AtClock {
    fn process(
        &mut self,
        music: &Music,
        _sidechain: Option<&StereoBlock>,
        audio: &mut StereoBlock,
    ) {
        let start = music.transport.time();
        let mut converted = StereoBlock::SILENCE;
        self.there.process(start, audio, &mut converted);
        for sidechain in &mut self.sidechains {
            // The same converter as for the sound itself, so that the two stay in step.
            if let Some(inside) = self.chain.sidechain_mut(sidechain.slot) {
                sidechain.there.process(start, &sidechain.sound, inside);
                sidechain.align.process(inside);
            }
        }
        self.chain.process(music, &mut converted);
        self.back.process(start, &converted, audio);
    }
}
