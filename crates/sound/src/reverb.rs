//! The room in which everything sounds.

#[cfg(test)]
mod tests;

use tonemill::{
    graph::NodeSpec,
    nodes::reverb::{
        DECAY, HIGH_CROSSOVER, HIGH_CUT, HIGH_DECAY_RATIO, LOW_CROSSOVER, LOW_DECAY_RATIO, NAME,
        PRE_DELAY, SIZE,
    },
    unit::{Hertz, Ratio, Seconds, Time},
};

/// How much of an echo enters the room.
pub(crate) const FROM_ECHOES: Ratio = Ratio(0.3);

/// A dark, long reverb. What enters it was cut by the equalizer of its bus.
pub(crate) fn node() -> NodeSpec {
    NodeSpec::new(NAME)
        .with_value(SIZE, Ratio(0.5))
        .with_value(DECAY, Seconds(8.0))
        .with_value(LOW_DECAY_RATIO, Ratio(0.75))
        .with_value(LOW_CROSSOVER, Hertz(200.0))
        .with_value(HIGH_DECAY_RATIO, Ratio(0.35))
        .with_value(HIGH_CROSSOVER, Hertz(2_000.0))
        .with_value(PRE_DELAY, Time::Seconds(0.0))
        .with_value(HIGH_CUT, Hertz(40_000.0))
}
