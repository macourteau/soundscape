//! Values in the graph that move slowly.

use tonemill::{graph::EdgeId, unit::Ratio};

use crate::arrangement::Message;

/// A value that is computed for every block, and that the core is told of when it has moved by more
/// than a listener could tell. The core goes there in a straight line within a control step.
#[derive(Debug)]
pub(crate) struct Dial {
    edge: EdgeId,
    /// What the core was told last.
    told: f32,
    /// The value of the block before.
    last: f32,
}

impl Dial {
    /// The share of a gain by which it may be off while it moves: 0.04 dB.
    const CLOSE: f32 = 0.005;

    /// The gain of an edge, of which the core has not been told anything.
    pub(crate) const fn gain(edge: EdgeId) -> Self {
        Self {
            edge,
            told: f32::NAN,
            last: f32::NAN,
        }
    }

    /// Goes to a value. Returns what to tell the core, if there is something. Where the value comes to
    /// rest, the core gets it exactly.
    pub(crate) fn set(&mut self, value: f32) -> Option<Message> {
        let rests = value.to_bits() == self.last.to_bits();
        self.last = value;
        let distance = (value - self.told).abs();
        let is_told = if rests {
            value.to_bits() == self.told.to_bits()
        } else {
            distance <= Self::CLOSE * self.told.abs()
        };
        if is_told {
            return None;
        }
        self.told = value;
        Some(Message::Gain(self.edge, Ratio(value.into())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the core is told of a gain that takes these values block by block.
    fn told(values: impl IntoIterator<Item = f32>) -> Vec<Option<f64>> {
        let mut dial = Dial::gain(EdgeId::from_name("an edge"));
        let told = values.into_iter().map(|value| match dial.set(value) {
            Some(Message::Gain(_, Ratio(gain))) => Some(gain),
            None => None,
            Some(other) => panic!("{other:?} is no gain"),
        });
        told.collect()
    }

    #[test]
    fn value_that_rests_is_told_once_and_exactly() {
        assert_eq!(told([0.5; 4]), [Some(0.5), None, None, None]);
        assert_eq!(told([0.0; 3]), [Some(0.0), None, None]);
        // The second one is too close to be told of while it moves.
        let close = 0.501;
        let expected = [Some(0.5), None, Some(f64::from(close)), None];
        assert_eq!(told([0.5, close, close, close]), expected);
    }

    #[test]
    fn core_is_never_far_behind_and_seldom_told() {
        let values: Vec<_> = (0..=10_000_u16)
            .map(|i| 0.1 + f32::from(i) * 5e-5)
            .collect();
        let told = told(values.iter().copied());
        assert!(told.iter().flatten().count() < 400);
        let mut known = 0.0;
        for (value, told) in values.iter().zip(told) {
            known = told.unwrap_or(known);
            let apart = 20.0 * (known / f64::from(*value)).log10();
            assert!(apart.abs() < 0.05, "{value}: {apart} dB");
        }
    }
}
