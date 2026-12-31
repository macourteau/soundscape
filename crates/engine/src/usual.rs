//! How loud the music usually is.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use crate::{
    audio::{Rate, SAMPLE_RATE, flush},
    dsp::{FLAT, StateVariable},
};

/// A sound this much weaker than the usual level, as a share of its power, is a pause: 20 dB.
const PAUSE: f32 = 0.01;

/// How much more a block counts than the mean of all before it while the memory of a bus fills. Music
/// opens with a swell, and so does an element that is switched on. A plain mean would lag behind it,
/// and the gain would dip by up to 2 dB.
const OPENING: f32 = 3.0;

/// The power that a mix of buses usually has, at the levels of this moment.
///
/// It is not measured behind the levels, where it would take its time to notice that a slider has
/// moved. It is computed: from the usual power of every bus before its level, and the level as it
/// is. So it follows a slider at once.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsualLevel {
    /// The share of a usual power that a block replaces once the memory is full.
    share: f32,
    buses: Box<[Bus]>,
    /// The low cut of all of them together.
    low_cut: StateVariable,
}

/// What is known of one bus, all of it before the level of the bus.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Bus {
    highs: Highs,
    /// The power of this block.
    power: f32,
    /// The mean power over the memory.
    usual: f32,
    /// Blocks remembered since its level was last 0.
    remembered: u32,
}

impl UsualLevel {
    /// For so many buses. The mean goes over so many seconds, in blocks of so many ticks. What lies
    /// below the low cut, in hertz, does not count.
    #[must_use]
    pub fn new(buses: usize, low_cut: f32, seconds: f32, ticks: f64, rate: Rate) -> Self {
        let bus = |_| Bus {
            highs: Highs::new(low_cut, ticks),
            power: 0.0,
            usual: 0.0,
            remembered: 0,
        };
        Self {
            share: ticks as f32 / (seconds * SAMPLE_RATE as f32),
            buses: (0..buses).map(bus).collect(),
            low_cut: StateVariable::new(low_cut, FLAT, rate),
        }
    }

    /// Measures what the bus with this number plays in this block, before its level. One that is not
    /// measured is as loud as in the block before.
    pub fn measure(&mut self, number: usize, left: &[f32], right: &[f32]) {
        let bus = &mut self.buses[number];
        bus.power = bus.highs.power(left, right);
    }

    /// Takes the block into account once every bus is measured, and returns the usual mean square of
    /// both channels. `sum` is that of all buses, behind their levels, and is used up.
    pub fn follow(&mut self, sum: [&mut [f32]; 2], level: impl Fn(usize) -> f32) -> f32 {
        // The mean is not enough here. For a single block, the power without the lows can only be
        // told from the sound without them.
        let [left, right] = sum;
        for (left, right) in left.iter_mut().zip(&mut *right) {
            [*left, *right] = self.low_cut.high([*left, *right]);
        }
        self.low_cut.flush();
        // In a pause, a block says nothing of how loud the music is. Otherwise the first note after it
        // would meet a level that is far too low.
        if mean_square(left, right) > PAUSE * self.at(&level) {
            self.remember(&level);
        }
        self.at(level)
    }

    /// The power to expect at these levels.
    fn at(&self, level: impl Fn(usize) -> f32) -> f32 {
        let powers = self.buses.iter().enumerate().map(|(number, bus)| {
            let level = level(number);
            bus.usual.max(0.0) * level * level
        });
        powers.sum()
    }

    /// Moves the usual power of every bus on by this block.
    ///
    /// An element at 0 plays nothing, so its bus says nothing about how loud it will be. When the
    /// level rises again, its memory fills as at the start of the music. It counts from that moment
    /// and not from the first note, so the pauses of an element whose notes are rare belong to it.
    fn remember(&mut self, level: impl Fn(usize) -> f32) {
        for (number, bus) in self.buses.iter_mut().enumerate() {
            bus.remembered = if level(number) > 0.0 {
                bus.remembered.saturating_add(1)
            } else {
                0
            };
            let share = (OPENING / bus.remembered as f32).clamp(self.share, 1.0);
            bus.usual = flush(bus.usual + (bus.power - bus.usual) * share);
        }
    }
}

/// The mean square of both channels.
fn mean_square(left: &[f32], right: &[f32]) -> f32 {
    /// How many are added up side by side, because the compiler may not reorder a plain sum of floats.
    const LANES: usize = 8;
    let mut sums = [0.0; LANES];
    for channel in [left, right] {
        // Few rates divide a block into whole groups.
        for group in channel.chunks(LANES) {
            for (sum, sample) in sums.iter_mut().zip(group) {
                *sum += sample * sample;
            }
        }
    }
    sums.iter().sum::<f32>() / (2 * left.len()) as f32
}

/// Measures the power of what is left of a sound without its lows. It looks for these at a low
/// rate, so that there can be one for every bus. In the long steps of a graph at 8 kHz that rate is
/// so low that tones around the cutoff count up to 1.6 dB too much.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Highs {
    lows: StateVariable,
}

impl Highs {
    /// Frames in a block.
    const FRAMES: usize = 8;

    /// The cutoff is in hertz, up to a few hundred. Each block has so many ticks.
    fn new(cutoff: f32, ticks: f64) -> Self {
        let frame = ticks / Self::FRAMES as f64 / f64::from(SAMPLE_RATE);
        let warped = (PI * f64::from(cutoff) * frame).tan();
        Self {
            lows: StateVariable::from_prototype(warped, 1.0 / f64::from(FLAT)),
        }
    }

    /// The mean square of both channels in this block, less that of the lows. The filter is late, so
    /// it can be below 0; only its mean is right: over time, the power of what a low-pass and a
    /// high-pass of the same cutoff keep add up to the whole.
    fn power(&mut self, left: &[f32], right: &[f32]) -> f32 {
        let mut power = 0.0;
        for frame in 0..Self::FRAMES {
            let means = [left, right].map(|side| {
                let [start, end] = [frame, frame + 1].map(|at| at * side.len() / Self::FRAMES);
                let mean = side[start..end].iter().sum::<f32>() / (end - start) as f32;
                f64::from(mean)
            });
            let [_, low] = self.lows.step(means);
            power += low.iter().map(|low| low * low).sum::<f64>();
        }
        self.lows.flush();
        mean_square(left, right) - (power / (2 * Self::FRAMES) as f64) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        audio::{BLOCK, Rate},
        test_sound::sine,
    };

    #[test]
    fn lows_and_the_rest_add_up_to_the_whole() {
        // Between them, the filters must neither lose nor count anything twice, or the bass would
        // move the threshold away from what is measured.
        for hertz in [40.0, 100.0, 250.0, 3_000.0] {
            let mut highs = Highs::new(100.0, BLOCK as f64);
            let mut cut = StateVariable::new(100.0, FLAT, Rate::CLOCK);
            let (mut computed, mut measured) = (0.0, 0.0);
            for mut block in sine(hertz, 4.0) {
                computed += highs.power(&block.left, &block.right);
                for (left, right) in block.left.iter_mut().zip(&mut block.right) {
                    [*left, *right] = cut.high([*left, *right]);
                }
                measured += mean_square(&block.left, &block.right);
            }
            let wrong = 10.0 * (computed / measured).log10();
            assert!(wrong.abs() < 0.2, "{hertz} Hz: {wrong} dB");
        }
    }
}
