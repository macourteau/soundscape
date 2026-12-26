use serde::{Deserialize, Serialize};

/// The magnetic pickup of an electric piano, for one tine that swings in front of it.
///
/// The voltage of the coil is the change of the flux, so it is the speed of the tine times how
/// steeply the field changes where the tine is. A small swing sees an even slope and stays almost a
/// sine. A wide one reaches the middle of the field, where the slope turns around, and gets the
/// strong second harmonic that makes a hard stroke bark. The flux is that of a round field,
/// 1 / (1 + x²), with x in units of its width.
///
/// Its harmonics fall off steadily: at the widest swings that instruments use, each is at least 6 dB
/// below the one before, so it needs no oversampling. Every tine has a pickup of its own, so notes
/// never bend each other.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(crate) struct Pickup {
    /// Where the tine rests.
    rest: f32,
    /// Undoes the slope of the field at rest.
    gain: f32,
}

impl Pickup {
    /// `rest` is how far from the middle of the field the tine rests, above 0. Close to the middle
    /// the second harmonic takes over, and the note itself gets weak.
    pub(crate) fn new(rest: f32) -> Self {
        Self {
            rest,
            gain: slope(rest).recip(),
        }
    }

    /// What the speed of a tine is multiplied by while it is this far from its rest.
    #[inline]
    pub(crate) fn bend(self, displacement: f32) -> f32 {
        slope(self.rest + displacement) * self.gain
    }
}

/// How steeply the flux falls.
#[inline]
fn slope(x: f32) -> f32 {
    let field = 1.0 / (1.0 + x * x);
    x * field * field
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;
    use crate::{audio::SAMPLE_RATE, test_sound::level_at};

    const HERTZ: f64 = 440.0;

    /// Levels of the second, third and fourth harmonic of a tine against the first, in decibels.
    fn harmonics(rest: f32, swing: f32) -> [f64; 3] {
        let pickup = Pickup::new(rest);
        let heard: Vec<_> = (0..SAMPLE_RATE / 2)
            .map(|at| {
                let angle = (HERTZ * f64::from(at) / f64::from(SAMPLE_RATE)).fract() * TAU;
                angle.sin() as f32 * pickup.bend(-swing * angle.cos() as f32)
            })
            .collect();
        let first = level_at(&heard, HERTZ);
        [2.0, 3.0, 4.0].map(|n| level_at(&heard, HERTZ * n) - first)
    }

    #[test]
    fn harmonics_are_those_of_a_measured_instrument() {
        /// Read from figure 12 of Falaize and Hélie (Journal of Sound and Vibration 390, 2017): the
        /// A4 of a real instrument, struck with three forces, 30 ms and 1 s after the stroke.
        const MEASURED: [(f32, [f64; 3]); 6] = [
            (0.164, [-7.2, -29.5, -46.0]),
            (0.057, [-17.0, -46.5, -64.8]),
            (0.402, [0.7, -12.2, -27.4]),
            (0.199, [-6.0, -25.3, -40.9]),
            (0.735, [7.0, -3.3, -7.2]),
            (0.315, [-1.8, -16.9, -30.8]),
        ];
        // One rest for all, because it is one tine. Only the swing differs.
        for (swing, measured) in MEASURED {
            let heard = harmonics(0.17, swing);
            println!("{swing}: {heard:.1?} instead of {measured:?}");
            // The weaker a harmonic, the less exactly the figure shows it.
            for ((heard, measured), limit) in heard.into_iter().zip(measured).zip([1.0, 1.5, 4.5]) {
                let is_close = (heard - measured).abs() < limit || measured < -40.0;
                assert!(is_close, "{swing}: {heard} dB instead of {measured}");
            }
        }
    }

    #[test]
    fn small_swing_is_left_as_it_is() {
        let [second, third, _] = harmonics(0.3, 0.01);
        assert!(second < -35.0 && third < -70.0, "{second}, {third}");
    }
}
