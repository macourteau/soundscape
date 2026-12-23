//! Repeatable randomness.

use serde::{Deserialize, Serialize};

use crate::{element::Element, time::SampleTime};

/// Draws values that depend only on what is asked, never on what was drawn before.
///
/// Every random decision goes through this. Changing one element therefore cannot reshuffle
/// another, and a decision comes out the same after a seek.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chance {
    seed: u32,
}

impl Chance {
    /// Decisions for one seed.
    #[must_use]
    pub const fn new(seed: u32) -> Self {
        Self { seed }
    }

    /// An evenly distributed 64-bit value for one decision.
    ///
    /// `slot` counts the stretches of time in which the decision is made once. `purpose` tells
    /// apart the decisions an element makes in the same slot.
    #[must_use]
    pub fn draw(self, element: Element, slot: u64, purpose: &str) -> u64 {
        let purpose = purpose.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        [u64::from(self.seed), element as u64, slot]
            .into_iter()
            .fold(purpose, |hash, part| mix(hash ^ mix(part)))
    }

    /// An evenly distributed choice from 0 to `count - 1`.
    #[must_use]
    pub fn choose(self, element: Element, slot: u64, purpose: &str, count: u32) -> u32 {
        let high_bits = self.draw(element, slot, purpose) >> 32;
        ((high_bits * u64::from(count)) >> 32) as u32
    }

    /// Where a value that moves slowly by itself is at a moment, from 0 to 1.
    ///
    /// Every `period` samples it passes through a point drawn for that moment, and rests there for
    /// an instant. It needs no stored state. It is for sound only: it is not a whole number.
    #[must_use]
    pub fn wander(self, element: Element, purpose: &str, period: u64, time: SampleTime) -> f32 {
        let point = |slot| self.choose(element, slot, purpose, 1 << 16) as f32 / 65_535.0;
        let slot = time.0 / period;
        let progress = (time.0 % period) as f32 / period as f32;
        let eased = progress * progress * (3.0 - 2.0 * progress);
        point(slot) + (point(slot + 1) - point(slot)) * eased
    }
}

/// The `SplitMix64` step: every input bit affects every output bit.
pub(crate) const fn mix(value: u64) -> u64 {
    let mut z = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_of_the_question_changes_the_answer() {
        let answer = Chance::new(1).draw(Element::Bass, 5, "pitch");
        assert_eq!(answer, Chance::new(1).draw(Element::Bass, 5, "pitch"));
        assert_ne!(answer, Chance::new(2).draw(Element::Bass, 5, "pitch"));
        assert_ne!(answer, Chance::new(1).draw(Element::Pads, 5, "pitch"));
        assert_ne!(answer, Chance::new(1).draw(Element::Bass, 6, "pitch"));
        assert_ne!(answer, Chance::new(1).draw(Element::Bass, 5, "length"));
    }

    #[test]
    fn choices_are_even() {
        let mut counts = [0; 3];
        for slot in 0..3000 {
            counts[Chance::new(9).choose(Element::Bells, slot, "pitch", 3) as usize] += 1;
        }
        assert!(
            counts.iter().all(|count| (900..1100).contains(count)),
            "{counts:?}"
        );
    }
}
