//! A delay that never changes its length.

use serde::{Deserialize, Serialize};

/// Holds the last samples of one channel and gives them back in blocks, untouched.
///
/// Because the length is fixed, a block costs no more than two copies. A block is read before it is
/// written, so the delay may be part of a feedback loop.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct FixedDelay {
    /// Written in a circle.
    memory: Vec<f32>,
    position: usize,
}

impl FixedDelay {
    /// A silent delay of this many samples, which must be at least one block.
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
