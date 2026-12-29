//! What happens to the mix of all buses.

#[cfg(test)]
mod tests;

use tonemill::{
    graph::NodeSpec,
    nodes::{
        basic::gain,
        compressor::{
            self, ATTACK, KNEE, MAKE_UP, RATIO, SIDECHAIN_LOW_CUT, SLOW_STAGE, SLOW_STAGE_ATTACK,
            SLOW_STAGE_RELEASE, THRESHOLD,
        },
        limiter::{self, CEILING},
        saturation::{self, CURVE, Curve, DRIVE},
    },
    unit::{Decibels, Hertz, Plain, Ratio, Seconds},
};

use crate::usual;

/// What the glue adds again: as much as it takes away on average, so that the loudness stays.
const MADE_UP: Decibels = Decibels(2.6);

/// The glue makes everything breathe a little together, like the compressor on the mix of a console.
/// Its threshold is against the usual level of the music, which moves it.
pub(crate) fn glue() -> NodeSpec {
    NodeSpec::new(compressor::NAME)
        .with_value(THRESHOLD, Decibels(-4.3))
        .with_value(RATIO, Plain(1.5))
        .with_value(KNEE, Decibels(6.0))
        .with_value(ATTACK, Seconds(0.03))
        .with_value(compressor::RELEASE, Seconds(0.1))
        .with_value(SLOW_STAGE, true)
        .with_value(SLOW_STAGE_ATTACK, Seconds(1.5))
        .with_value(SLOW_STAGE_RELEASE, Seconds(12.0))
        .with_value(SIDECHAIN_LOW_CUT, Hertz(usual::LOW_CUT.into()))
        .with_value(MAKE_UP, MADE_UP)
}

/// A gain that does the same to a bus alone, once the reduction of the glue moves it.
pub(crate) fn glued() -> NodeSpec {
    NodeSpec::new(gain::NAME).with_value(gain::GAIN, MADE_UP)
}

/// The saturation leaves normal levels almost alone and rounds what comes close to full scale, so
/// that the limiter has even less to do.
pub(crate) fn saturation() -> NodeSpec {
    NodeSpec::new(saturation::NAME)
        .with_value(CURVE, Curve::Cubic)
        .with_value(DRIVE, Decibels(6.0))
}

/// How loud the mix goes into the saturation. The drive is made for sound with higher peaks, so this
/// sets how much is bent.
pub(crate) const INTO_SATURATION: f32 = 0.27;

/// The gain from the saturation to the limiter. It takes that back, along with what the saturation
/// adds to quiet sound, and makes the mix twice as loud. That uses the room which the built-in scenes
/// leave below full scale. It comes after the saturation, so that it does not change the tone.
pub(crate) const INTO_LIMITER: Ratio = Ratio(2.0 / (0.27 * 1.032));

/// The limiter only catches overload.
pub(crate) fn limiter() -> NodeSpec {
    NodeSpec::new(limiter::NAME)
        .with_value(CEILING, Decibels(-1.0))
        .with_value(limiter::RELEASE, Seconds(0.22))
}
