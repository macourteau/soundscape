//! A delay that never changes its length.

use serde::{Deserialize, Serialize};

use crate::audio::StereoBlock;

/// Holds the last samples of one channel and gives them back in blocks, untouched.
///
/// Because the length is fixed, a block costs no more than a few copies. In a feedback loop, read a
/// block before writing the next one; the delay must then be at least one block long.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct FixedDelay {
    /// Written in a circle.
    memory: Vec<f32>,
    position: usize,
}

impl FixedDelay {
    /// A silent delay of this many samples.
    pub(crate) fn new(length: usize) -> Self {
        Self {
            memory: vec![0.0; length],
            position: 0,
        }
    }

    /// Copies out the oldest samples.
    pub(crate) fn read(&self, block: &mut [f32]) {
        let (newer, older) = self.memory.split_at(self.position);
        let (start, end) = block.split_at_mut(older.len().min(block.len()));
        start.copy_from_slice(&older[..start.len()]);
        end.copy_from_slice(&newer[..end.len()]);
    }

    /// Replaces the oldest samples.
    pub(crate) fn write(&mut self, block: &[f32]) {
        let (newer, older) = self.memory.split_at_mut(self.position);
        let (start, end) = block.split_at(older.len().min(block.len()));
        older[..start.len()].copy_from_slice(start);
        newer[..end.len()].copy_from_slice(end);
        self.position = (self.position + block.len()) % self.memory.len();
    }

    /// Replaces a block by the one that came this delay earlier. Any length works, zero included.
    pub(crate) fn process(&mut self, mut block: &mut [f32]) {
        while !block.is_empty() && !self.memory.is_empty() {
            let oldest = &mut self.memory[self.position..];
            let count = oldest.len().min(block.len());
            let (now, rest) = block.split_at_mut(count);
            now.swap_with_slice(&mut oldest[..count]);
            self.position = (self.position + count) % self.memory.len();
            block = rest;
        }
    }
}

/// A [`FixedDelay`] for each channel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct StereoDelay([FixedDelay; 2]);

impl StereoDelay {
    /// A silent delay of this many samples.
    pub(crate) fn new(length: usize) -> Self {
        Self([(); 2].map(|()| FixedDelay::new(length)))
    }

    /// Whether it has no length, and so gives back every block at once.
    pub(crate) fn is_empty(&self) -> bool {
        self.0[0].memory.is_empty()
    }

    /// Replaces a block by the one that came this delay earlier.
    pub(crate) fn process(&mut self, audio: &mut StereoBlock) {
        if self.is_empty() {
            return;
        }
        let [left, right] = &mut self.0;
        left.process(&mut audio.left);
        right.process(&mut audio.right);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_sound::{Recording, noise};

    #[test]
    fn gives_back_every_sample_after_its_length() {
        // Exactly one block, a multiple of it, and lengths that make blocks wrap around.
        for length in [8, 11, 16, 29] {
            let mut delay = FixedDelay::new(length);
            let sent: Vec<_> = (1..=160_u8).map(f32::from).collect();
            let mut heard = Vec::new();
            for block in sent.as_chunks::<8>().0 {
                let mut oldest = [0.0; 8];
                delay.read(&mut oldest);
                delay.write(block);
                heard.extend(oldest);
            }
            assert_eq!(heard[..length], vec![0.0; length]);
            assert_eq!(heard[length..], sent[..sent.len() - length]);
        }
    }

    #[test]
    fn delays_both_channels_alike() {
        for length in [0, 5, 200] {
            let mut delay = StereoDelay::new(length);
            let blocks = noise(1.0, 0.02).map(|mut block| {
                block.right.iter_mut().for_each(|sample| *sample *= -0.5);
                block
            });
            let sent = Recording::of(blocks);
            let heard = Recording::of(sent.blocks().map(|mut block| {
                delay.process(&mut block);
                block
            }));
            for (heard, sent) in [(&heard.left, &sent.left), (&heard.right, &sent.right)] {
                assert_eq!(heard[..length], vec![0.0; length]);
                assert_eq!(heard[length..], sent[..sent.len() - length]);
            }
        }
    }

    #[test]
    fn replaces_blocks_in_place_at_any_length() {
        for length in [0, 1, 7, 8, 29] {
            let mut delay = FixedDelay::new(length);
            let sent: Vec<_> = (1..=160_u8).map(f32::from).collect();
            let mut heard = sent.clone();
            heard.chunks_mut(8).for_each(|block| delay.process(block));
            assert_eq!(heard[..length], vec![0.0; length]);
            assert_eq!(heard[length..], sent[..sent.len() - length]);
        }
    }
}
