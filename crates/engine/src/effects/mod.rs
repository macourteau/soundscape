//! Effects change the sound of a track, an element, a shared bus or the master.
//!
//! To add one: write its module with a type that implements [`Effect`], then add it to
//! [`EffectId`] and [`AnyEffect`]. The compiler points at every place that needs it.

mod echo;

use serde::{Deserialize, Serialize};

use crate::{audio::StereoBlock, music::Music};
use echo::Echo;

/// A sound effect that is running.
///
/// All of its state must be serialized, because a snapshot copies it, except caches that can be
/// computed again. It must not allocate memory after it is created.
pub trait Effect {
    /// Replaces one block of sound with the effect's version of it, without any of the original:
    /// an echo returns only its repeats. Where the original is wanted, [`SlotSettings::mix`] adds it.
    fn process(&mut self, music: &Music, audio: &mut StereoBlock);
}

/// Names an effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EffectId {
    /// Dark repeats, one beat apart.
    Echo,
}

impl EffectId {
    /// Creates the effect, silent.
    #[must_use]
    pub fn build(self) -> AnyEffect {
        match self {
            Self::Echo => AnyEffect::Echo(Echo::default()),
        }
    }
}

/// Any effect, in a form a snapshot can hold.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AnyEffect {
    /// See [`EffectId::Echo`].
    Echo(Echo),
}

impl AnyEffect {
    fn get_mut(&mut self) -> &mut dyn Effect {
        match self {
            Self::Echo(echo) => echo,
        }
    }
}

/// An effect and how much of it is heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotSettings {
    /// The effect.
    pub effect: EffectId,
    /// From 0, only the original sound, to 1, only the effect.
    pub mix: f32,
}

/// The effect slots of a track or bus, in order.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct EffectChain {
    slots: Vec<Slot>,
}

impl EffectChain {
    /// Creates the effects, silent.
    #[must_use]
    pub fn new(settings: &[SlotSettings]) -> Self {
        let slots = settings.iter().map(|settings| Slot {
            effect: settings.effect.build(),
            mix: settings.mix,
        });
        Self {
            slots: slots.collect(),
        }
    }

    /// Whether there are no effects, so that sound passes unchanged.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Runs one block of sound through every effect.
    pub fn process(&mut self, music: &Music, audio: &mut StereoBlock) {
        for slot in &mut self.slots {
            slot.process(music, audio);
        }
    }
}

/// An effect in its place on a track or bus.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Slot {
    effect: AnyEffect,
    mix: f32,
}

impl Slot {
    fn process(&mut self, music: &Music, audio: &mut StereoBlock) {
        let mut wet = audio.clone();
        self.effect.get_mut().process(music, &mut wet);
        let blend = |original: &mut [f32], wet: &[f32]| {
            for (sample, wet) in original.iter_mut().zip(wet) {
                *sample += (wet - *sample) * self.mix;
            }
        };
        blend(&mut audio.left, &wet.left);
        blend(&mut audio.right, &wet.right);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::BLOCK;

    #[test]
    fn mix_blends_the_original_with_the_effect() {
        // A fresh echo is silent, so what remains is the share of the original.
        let mut chain = EffectChain::new(&[SlotSettings {
            effect: EffectId::Echo,
            mix: 0.25,
        }]);
        let mut audio = StereoBlock {
            left: [0.8; BLOCK],
            right: [-0.4; BLOCK],
        };
        chain.process(&Music::default(), &mut audio);
        assert!(audio.left.iter().all(|s| (s - 0.6).abs() < 1e-6));
        assert!(audio.right.iter().all(|s| (s + 0.3).abs() < 1e-6));
    }
}
