//! Stereo sample buffers.

use std::ops::Range;

/// Samples per second, everywhere in the engine.
pub const SAMPLE_RATE: u32 = 48_000;

/// Samples per channel that the engine produces at a time (2.7 ms). Control changes take effect
/// between blocks; notes start on their exact sample inside one.
pub const BLOCK: usize = 128;

/// One block of stereo audio.
#[derive(Debug, Clone, PartialEq)]
pub struct StereoBlock {
    /// Left channel.
    pub left: [f32; BLOCK],
    /// Right channel.
    pub right: [f32; BLOCK],
}

impl StereoBlock {
    /// A block of silence.
    pub const SILENCE: Self = Self {
        left: [0.0; BLOCK],
        right: [0.0; BLOCK],
    };

    /// Turns the block into silence.
    pub fn clear(&mut self) {
        *self = Self::SILENCE;
    }

    /// Borrows part of the block for writing.
    pub fn slice_mut(&mut self, range: Range<usize>) -> StereoMut<'_> {
        StereoMut {
            left: &mut self.left[range.clone()],
            right: &mut self.right[range],
        }
    }

    /// Adds `other`, scaled by a gain.
    pub fn add(&mut self, other: &Self, gain: Gain) {
        for i in 0..BLOCK {
            let gain = gain.at(i);
            self.left[i] += other.left[i] * gain;
            self.right[i] += other.right[i] * gain;
        }
    }

    /// The largest absolute sample value.
    #[must_use]
    pub fn peak(&self) -> f32 {
        self.left
            .iter()
            .chain(&self.right)
            .fold(0.0, |peak, sample| peak.max(sample.abs()))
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

    /// The gain at one sample of the block.
    #[must_use]
    pub fn at(self, index: usize) -> f32 {
        self.from + (self.to - self.from) * ((index + 1) as f32 / BLOCK as f32)
    }

    /// Both gains applied one after the other.
    #[must_use]
    pub fn times(self, other: Self) -> Self {
        Self {
            from: self.from * other.from,
            to: self.to * other.to,
        }
    }

    /// This gain multiplied by a fixed factor.
    #[must_use]
    pub fn scaled(self, factor: f32) -> Self {
        Self {
            from: self.from * factor,
            to: self.to * factor,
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
        let gain = Gain { from: 0.0, to: 1.0 };
        assert!(gain.at(0) > 0.0);
        assert!((gain.at(BLOCK - 1) - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn flush_removes_only_inaudible_values() {
        assert_eq!(flush(-1e-20).to_bits(), 0);
        assert!((flush(1e-9) - 1e-9).abs() < f32::EPSILON * 1e-9);
    }
}
