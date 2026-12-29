//! Stereo sample buffers.

use std::{
    array, iter,
    ops::{Deref, DerefMut, Range},
    slice,
};

use serde::{Deserialize, Serialize};

use crate::time::SampleTime;

/// Ticks per second of the clock that the music follows, and the usual number of samples per
/// second. Both are the same unless an engine has another [`Rate`].
pub const SAMPLE_RATE: u32 = 48_000;

/// Ticks that the engine produces at a time (2.7 ms). Control changes take effect between blocks;
/// notes start on their exact sample inside one.
pub const BLOCK: usize = 128;

/// The most samples per channel in a block. The browser plays at the rate of the clock only, and
/// needs no more room than that.
pub(crate) const MOST: usize = if cfg!(target_arch = "wasm32") {
    BLOCK
} else {
    Rate::HIGHEST as usize * BLOCK / SAMPLE_RATE as usize
};

/// How many samples the sound has per second.
///
/// Whatever it is, the clock has [`SAMPLE_RATE`] ticks per second, so the music stays the same. In
/// the browser both are always equal, and constants, so that its code is as if there were no other
/// rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rate(u32);

impl Rate {
    /// One sample for each tick.
    pub const CLOCK: Self = Self(SAMPLE_RATE);

    /// Fewer samples per second would leave out most of what can be heard.
    pub const LOWEST: u32 = 8_000;
    /// It decides how much room a block takes. Twice as many would still sound the same. With four
    /// times as many, the lows of drums are 8 dB too loud, because single precision does not hold
    /// how little a slow filter changes from one sample to the next.
    pub const HIGHEST: u32 = 192_000;

    /// A rate in samples per second, from [`LOWEST`](Self::LOWEST) to [`HIGHEST`](Self::HIGHEST).
    #[must_use]
    pub fn new(hertz: u32) -> Option<Self> {
        (Self::LOWEST..=Self::HIGHEST)
            .contains(&hertz)
            .then_some(Self(hertz))
    }

    /// Samples per second.
    #[must_use]
    pub const fn hertz(self) -> u32 {
        if cfg!(target_arch = "wasm32") {
            SAMPLE_RATE
        } else {
            self.0
        }
    }

    /// Whether there is one sample for each tick.
    #[must_use]
    pub const fn is_clock(self) -> bool {
        self.hertz() == SAMPLE_RATE
    }

    /// Samples for each tick.
    pub(crate) fn per_tick(self) -> f64 {
        f64::from(self.hertz()) / f64::from(SAMPLE_RATE)
    }

    /// The highest frequency of a partial, in hertz. Those above are left out, well before they
    /// could fold back.
    pub(crate) fn highest_partial(self) -> f32 {
        (self.hertz() as f32 * 0.45).min(16_000.0)
    }

    /// The sample nearest to a moment, counted from the start of the timeline.
    #[must_use]
    pub const fn sample(self, time: SampleTime) -> u64 {
        (time.0 * self.hertz() as u64 + SAMPLE_RATE as u64 / 2) / SAMPLE_RATE as u64
    }

    /// Samples in some ticks.
    #[must_use]
    pub const fn samples(self, ticks: usize) -> usize {
        self.sample(SampleTime(ticks as u64)) as usize
    }

    /// Samples in the block that holds a moment. Where they do not come out even, some blocks have
    /// one more than others.
    #[must_use]
    pub const fn block(self, time: SampleTime) -> usize {
        let start = time.0 - time.0 % BLOCK as u64;
        let [start, end] = [
            self.sample(SampleTime(start)),
            self.sample(SampleTime(start + BLOCK as u64)),
        ];
        (end - start) as usize
    }
}

/// The samples of one channel in a block.
#[derive(Debug, Clone)]
pub struct Channel {
    samples: [f32; MOST],
    len: usize,
    /// Whether every sample is known to be 0. It saves the work of adding and scaling nothing.
    /// Whoever borrows the samples for writing ends it, and only [`silence`](Self::silence) brings
    /// it back.
    is_silent: bool,
}

impl Channel {
    const SILENCE: Self = Self {
        samples: [0.0; MOST],
        len: BLOCK,
        is_silent: true,
    };

    /// Turns the channel into silence of some length.
    fn silence(&mut self, len: usize) {
        // Nothing is known of what lies behind the end of a shorter block.
        let is_done = self.is_silent && len <= self.length();
        self.len = len;
        if !is_done {
            self.fill(0.0);
            self.is_silent = true;
        }
    }

    /// Adds `other`, scaled by a gain.
    fn add(&mut self, other: &Self, gain: Gain) {
        if other.is_silent || gain.is_zero() {
            return;
        }
        let pairs = self.iter_mut().zip(other);
        // Most gains stay as they are, and then the work is much less.
        if gain.is_constant() {
            pairs.for_each(|(own, other)| *own += other * gain.to);
        } else {
            let gain = gain.over(other.len());
            let pairs = pairs.enumerate();
            pairs.for_each(|(i, (own, other))| *own += other * gain(i));
        }
    }

    /// Applies a gain.
    fn scale(&mut self, gain: Gain) {
        if self.is_silent {
            return;
        }
        let gain = gain.over(self.len());
        let samples = self.iter_mut().enumerate();
        samples.for_each(|(i, sample)| *sample *= gain(i));
    }

    const fn length(&self) -> usize {
        if cfg!(target_arch = "wasm32") {
            BLOCK
        } else {
            self.len
        }
    }
}

impl Deref for Channel {
    type Target = [f32];

    fn deref(&self) -> &[f32] {
        &self.samples[..self.length()]
    }
}

impl DerefMut for Channel {
    fn deref_mut(&mut self) -> &mut [f32] {
        self.is_silent = false;
        let length = self.length();
        &mut self.samples[..length]
    }
}

impl PartialEq for Channel {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl From<&[f32; BLOCK]> for Channel {
    fn from(samples: &[f32; BLOCK]) -> Self {
        let mut channel = Self::SILENCE;
        channel.copy_from_slice(samples);
        channel
    }
}

impl From<[f32; BLOCK]> for Channel {
    fn from(samples: [f32; BLOCK]) -> Self {
        Self::from(&samples)
    }
}

impl IntoIterator for Channel {
    type Item = f32;
    type IntoIter = iter::Take<array::IntoIter<f32, MOST>>;

    fn into_iter(self) -> Self::IntoIter {
        let length = self.length();
        self.samples.into_iter().take(length)
    }
}

impl<'a> IntoIterator for &'a Channel {
    type Item = &'a f32;
    type IntoIter = slice::Iter<'a, f32>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a mut Channel {
    type Item = &'a mut f32;
    type IntoIter = slice::IterMut<'a, f32>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

/// One block of stereo audio. Both channels have the same length.
#[derive(Debug, Clone, PartialEq)]
pub struct StereoBlock {
    /// Left channel.
    pub left: Channel,
    /// Right channel.
    pub right: Channel,
}

impl StereoBlock {
    /// A block of silence at the rate of the clock.
    pub const SILENCE: Self = Self {
        left: Channel::SILENCE,
        right: Channel::SILENCE,
    };

    /// Turns the block into silence of some length.
    pub fn silence(&mut self, len: usize) {
        self.left.silence(len);
        self.right.silence(len);
    }

    /// Turns the block into silence.
    pub fn clear(&mut self) {
        self.silence(self.left.len());
    }

    /// Borrows the part of the block that lasts for some ticks for writing.
    pub(crate) fn slice_mut(&mut self, range: Range<usize>, ticks: usize) -> StereoMut<'_> {
        StereoMut {
            left: &mut self.left[range.clone()],
            right: &mut self.right[range],
            ticks,
        }
    }

    /// Adds `other`, scaled by a gain.
    pub fn add(&mut self, other: &Self, gain: Gain) {
        self.left.add(&other.left, gain);
        self.right.add(&other.right, gain);
    }

    /// Whether there is nothing at all to hear.
    pub(crate) fn is_silent(&self) -> bool {
        let is_zero =
            |channel: &Channel| channel.is_silent || channel.iter().all(|&sample| sample == 0.0);
        is_zero(&self.left) && is_zero(&self.right)
    }

    /// Applies a gain.
    pub(crate) fn scale(&mut self, gain: Gain) {
        self.left.scale(gain);
        self.right.scale(gain);
    }

    /// The largest absolute sample value.
    #[must_use]
    pub fn peak(&self) -> f32 {
        // Side by side, because each comparison would otherwise wait for the one before.
        const LANES: usize = 8;
        let larger = |a: f32, b: f32| if b > a { b } else { a };
        let mut peaks = [0.0; LANES];
        for channel in [&self.left, &self.right] {
            // Few rates divide a block into whole groups.
            for group in channel.chunks(LANES) {
                for (peak, sample) in peaks.iter_mut().zip(group) {
                    *peak = larger(*peak, sample.abs());
                }
            }
        }
        peaks.into_iter().fold(0.0, larger)
    }
}

impl Default for StereoBlock {
    fn default() -> Self {
        Self::SILENCE
    }
}

/// A writable stretch of stereo audio, at most one block long. Both channels have the same length.
#[derive(Debug)]
pub struct StereoMut<'a> {
    /// Left channel.
    pub left: &'a mut [f32],
    /// Right channel.
    pub right: &'a mut [f32],
    /// How long it lasts on the clock.
    pub ticks: usize,
}

/// A gain that moves in a straight line across one block, so that changes do not click.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gain {
    /// Gain at the end of the previous block.
    pub from: f32,
    /// Gain at the end of this block.
    pub to: f32,
}

impl Gain {
    /// The same gain for the whole block.
    #[must_use]
    pub const fn constant(gain: f32) -> Self {
        Self {
            from: gain,
            to: gain,
        }
    }

    /// Whether it does not move.
    fn is_constant(self) -> bool {
        self.from.to_bits() == self.to.to_bits()
    }

    /// Whether nothing is heard at any sample.
    fn is_zero(self) -> bool {
        self.from == 0.0 && self.to == 0.0
    }

    /// The gain at each sample of a block of some length.
    pub(crate) fn over(self, samples: usize) -> impl Fn(usize) -> f32 {
        let step = 1.0 / samples as f32;
        move |index| self.from + (self.to - self.from) * ((index + 1) as f32 * step)
    }

    /// Both gains applied one after the other.
    #[must_use]
    pub fn times(self, other: Self) -> Self {
        Self {
            from: self.from * other.from,
            to: self.to * other.to,
        }
    }
}

/// Replaces values far below hearing with zero.
///
/// Feedback and decays must pass through this. Otherwise they end in denormal numbers, which slow
/// the processor sharply and which WebAssembly cannot turn off.
#[must_use]
pub fn flush(sample: f32) -> f32 {
    if sample.abs() < 1e-15 { 0.0 } else { sample }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gain_reaches_its_target_on_the_last_sample() {
        for samples in [117, BLOCK] {
            let gain = Gain { from: 0.0, to: 1.0 }.over(samples);
            assert!(gain(0) > 0.0);
            assert!((gain(samples - 1) - 1.0).abs() < 1e-6);
        }
    }

    /// Every length that blocks have at some rates: whole groups of samples and not.
    const LENGTHS: [usize; 5] = [21, 22, 117, BLOCK, MOST];

    /// A different sample at every place, some below zero.
    fn ragged(len: usize) -> StereoBlock {
        let mut block = StereoBlock::SILENCE;
        block.silence(len);
        let sample = |i: usize| ((i * 37 + 11) % 64) as f32 / 32.0 - 1.0;
        for (i, (left, right)) in block.left.iter_mut().zip(&mut block.right).enumerate() {
            [*left, *right] = [sample(i), sample(i + 7)];
        }
        block
    }

    #[test]
    fn sounds_are_added_and_scaled_sample_by_sample() {
        let gains = [[1.0, 1.0], [0.3, 0.3], [0.0, 0.7], [0.7, 0.0], [0.0, 0.0]];
        for (len, [from, to]) in LENGTHS.into_iter().flat_map(|len| gains.map(|g| (len, g))) {
            let gain = Gain { from, to };
            let step = 1.0 / len as f32;
            let at = |i: usize| from + (to - from) * ((i + 1) as f32 * step);
            let [mut sum, mut scaled] = [ragged(len), ragged(len)];
            let mut other = StereoBlock::SILENCE;
            other.silence(len);
            [other.left, other.right] = [sum.right.clone(), sum.left.clone()];
            sum.add(&other, gain);
            scaled.scale(gain);
            let own = ragged(len);
            for i in 0..len {
                let [left, right] = [own.left[i], own.right[i]];
                assert_eq!(sum.left[i], left + right * at(i), "{len} {gain:?}");
                assert_eq!(sum.right[i], right + left * at(i), "{len} {gain:?}");
                assert_eq!(scaled.left[i], left * at(i), "{len} {gain:?}");
                assert_eq!(scaled.right[i], right * at(i), "{len} {gain:?}");
            }
        }
    }

    #[test]
    fn a_block_is_silent_until_something_is_written_to_it() {
        for len in LENGTHS {
            let mut block = ragged(len);
            assert!(!block.is_silent());
            // The next block can be longer, and finds nothing of this one.
            for len in [len - 1, len, len - 1] {
                block.silence(len);
                assert_eq!([block.left.len(), block.right.len()], [len; 2]);
                assert!(block.is_silent());
                assert!(block.left.iter().chain(&block.right).all(|&s| s == 0.0));
            }
            block.right[len - 2] = 0.5;
            assert!(!block.is_silent());
            let mut sum = ragged(len - 1);
            sum.add(&block, Gain::constant(1.0));
            assert_eq!(sum.right[len - 2], ragged(len - 1).right[len - 2] + 0.5);
            block.clear();
            block.add(&ragged(len - 1), Gain::constant(1.0));
            assert_eq!(block, ragged(len - 1));
        }
    }

    #[test]
    fn the_peak_is_found_at_every_place() {
        for len in LENGTHS {
            for place in 0..2 * len {
                let mut block = StereoBlock::SILENCE;
                block.silence(len);
                block.left.fill(0.1);
                block.right.fill(-0.1);
                let mut samples = block.left.iter_mut().chain(&mut block.right);
                *samples.nth(place).expect("a place in the block") = -0.5;
                assert_eq!(block.peak(), 0.5, "{place} of {len}");
            }
        }
        assert_eq!(StereoBlock::SILENCE.peak(), 0.0);
    }

    #[test]
    fn flush_removes_only_inaudible_values() {
        assert_eq!(flush(-1e-20).to_bits(), 0);
        assert!((flush(1e-9) - 1e-9).abs() < f32::EPSILON * 1e-9);
    }
}
