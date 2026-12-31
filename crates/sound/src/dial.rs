//! Values in the graph that move slowly.

use tonemill::{
    graph::{EdgeId, NodeId},
    parameter::{Key, Value},
    unit::{Decibels, Hertz, Plain, Ratio, Unit},
};

use crate::arrangement::{Message, Parameter};

/// A value that is computed for every block, and that the core is told of when it has moved by more
/// than a listener could tell. The core goes there in a straight line within a control step.
#[derive(Debug)]
pub(crate) struct Dial {
    of: Of,
    /// What the core was told last.
    told: f32,
    /// The value of the block before.
    last: f32,
}

/// What it moves.
#[derive(Debug)]
enum Of {
    Gain(EdgeId),
    Number(Parameter, Unit),
}

impl Dial {
    /// The share of a value by which it may be off while it moves. For a gain it is 0.04 dB, and for
    /// a frequency a twelfth of a semitone.
    const CLOSE: f32 = 0.005;

    /// The same for decibels.
    const CLOSE_DECIBELS: f32 = 0.04;

    /// The gain of an edge. The core has not been told anything of it, nor of the others here.
    pub(crate) const fn gain(edge: EdgeId) -> Self {
        Self::new(Of::Gain(edge))
    }

    pub(crate) const fn hertz(node: NodeId, key: Key<Hertz>) -> Self {
        Self::number(Parameter::new(node, key), Unit::Hertz)
    }

    pub(crate) const fn decibels(node: NodeId, key: Key<Decibels>) -> Self {
        Self::number(Parameter::new(node, key), Unit::Decibels)
    }

    pub(crate) const fn plain(node: NodeId, key: Key<Plain>) -> Self {
        Self::number(Parameter::new(node, key), Unit::Plain)
    }

    /// A number in this unit.
    pub(crate) const fn number(parameter: Parameter, unit: Unit) -> Self {
        Self::new(Of::Number(parameter, unit))
    }

    const fn new(of: Of) -> Self {
        Self {
            of,
            told: f32::NAN,
            last: f32::NAN,
        }
    }

    /// The value that the core knows, once there is one.
    pub(crate) const fn told(&self) -> f32 {
        self.told
    }

    /// Goes to a value. Returns what to tell the core, if there is something. Where the value comes to
    /// rest, the core gets it exactly.
    pub(crate) fn set(&mut self, value: f32) -> Option<Message> {
        let rests = value.to_bits() == self.last.to_bits();
        self.last = value;
        let close = match self.of {
            Of::Number(_, Unit::Decibels) => Self::CLOSE_DECIBELS,
            _ => Self::CLOSE * self.told.abs(),
        };
        let is_told = if rests {
            value.to_bits() == self.told.to_bits()
        } else {
            (value - self.told).abs() <= close
        };
        if is_told {
            return None;
        }
        self.told = value;
        let value = f64::from(value);
        Some(match self.of {
            Of::Gain(edge) => Message::Gain(edge, Ratio(value)),
            Of::Number(parameter, unit) => {
                let number = value;
                Message::Value(parameter, Value::Number { number, unit })
            }
        })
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
