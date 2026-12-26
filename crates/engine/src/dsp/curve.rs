use serde::{Deserialize, Serialize};

use crate::audio::{Rate, flush};

/// A soft curve that bends loud sound and leaves quiet sound as it is. It has no state.
///
/// Its harmonics lie so low, and fall so quickly, that sound without much above 3 kHz needs no
/// oversampling. On a sum of notes it would add tones between them, some lower than the notes, so
/// each note goes through it alone.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Curve {
    drive: f32,
    offset: f32,
    /// What silence would come out as.
    rest: f32,
    /// Undoes the slope of the curve around silence.
    gain: f32,
}

impl Curve {
    /// Sound is multiplied by `drive`, above 0, on its way in. `offset` moves it away from the
    /// middle of the curve, which adds even harmonics to the odd ones, and a constant that a
    /// [`SlowHighPass`] has to take out.
    pub(crate) fn new(drive: f32, offset: f32) -> Self {
        let square = 1.0 + offset * offset;
        Self {
            drive,
            offset,
            rest: offset / square.sqrt(),
            gain: square * square.sqrt() / drive,
        }
    }

    pub(crate) fn at(self, sample: f32) -> f32 {
        let driven = sample * self.drive + self.offset;
        (driven / (1.0 + driven * driven).sqrt() - self.rest) * self.gain
    }
}

/// Takes the constant part out of two signals and leaves what can be heard: they lose 3 dB at
/// 7.6 Hz and 0.15 dB at 41 Hz.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct SlowHighPass {
    average: [f32; 2],
}

impl SlowHighPass {
    pub(crate) fn process(&mut self, rate: Rate, [first, second]: [&mut [f32]; 2]) {
        let kept = Self::kept(rate);
        // Each step waits for the one before it. Taking both signals together saves half of that.
        for (first, second) in first.iter_mut().zip(second) {
            for (average, sample) in self.average.iter_mut().zip([first, second]) {
                *sample = without_average(*sample, average, kept);
            }
        }
        self.average = self.average.map(flush);
    }

    /// Share of the average that is left after a sample.
    pub(super) fn kept(rate: Rate) -> f32 {
        /// The same after a tick.
        const KEPT: f32 = 0.999;
        KEPT.powf(rate.per_tick().recip() as f32)
    }
}

/// One sample of a [`SlowHighPass`], which says how much of the average is
/// [`kept`](SlowHighPass::kept). The average has to pass through [`flush`] now and then.
#[inline]
pub(super) fn without_average(sample: f32, average: &mut f32, kept: f32) -> f32 {
    *average = *average * kept + sample * (1.0 - kept);
    sample - *average
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_sound::{level_at, sine};

    /// Levels of the first three harmonics of a sine after the curve, in decibels above that of the
    /// sine. Its peak times the drive is `peak`.
    fn harmonics(peak: f32, offset: f32) -> [f64; 3] {
        const DRIVE: f32 = 4.0;
        let curve = Curve::new(DRIVE, offset);
        let clean = sine(375.0, 0.5).flat_map(|block| block.left);
        let bent = clean.map(|sample| curve.at(sample * peak / DRIVE) * DRIVE / peak);
        let bent: Vec<_> = bent.collect();
        [1.0, 2.0, 3.0].map(|n| level_at(&bent, 375.0 * n))
    }

    #[test]
    fn harmonics_grow_with_level_and_the_second_needs_an_offset() {
        for (peak, offset) in [(0.05, 0.2), (0.2, 0.2), (0.2, 0.0)] {
            // The first terms of the curve's series around its offset.
            let square = 1.0 + offset * offset;
            let expected = [
                1.0,
                0.75 * offset * peak / square,
                peak * peak * (1.0 - 4.0 * offset * offset) / (8.0 * square * square),
            ];
            let heard = harmonics(peak as f32, offset as f32);
            for (heard, expected) in heard.into_iter().zip(expected) {
                let expected = 20.0 * f64::max(expected, 1e-5).log10();
                let close = (heard - expected).abs() < 0.5 || heard.max(expected) <= -100.0;
                assert!(close, "{peak}, {offset}: {heard} instead of {expected}");
            }
        }
        let loss = harmonics(1.0, 0.2)[0];
        assert!((-2.2..-1.8).contains(&loss), "{loss}");
    }
}
