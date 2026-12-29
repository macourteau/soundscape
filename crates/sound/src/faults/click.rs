//! Clicks: a sound that breaks off or bends within a sample.

use soundscape_engine::{audio::SAMPLE_RATE, test_sound::Recording};

/// The most obvious click.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Click {
    /// How many times larger it is than the bends around it.
    pub(super) contrast: f32,
    /// Seconds from the start.
    pub(super) at: f64,
}

/// Samples in the cells whose largest bends are compared: 1.3 ms.
const CELL: usize = 64;

/// Cells on each side of a click that could hold something like it: 27 ms. The lowest bass, whose
/// wave can have a sharp edge in every cycle, takes 25 ms for one.
const NEAR: usize = 20;

/// The smallest click that counts. The master doubles it to -54 dB below full scale, which is close
/// to silence even at a high volume.
const SMALLEST: f32 = 1e-3;

/// The click that stands out most.
///
/// Every sample is compared with a straight line through its neighbours. Smooth sound hardly leaves
/// that line, and noise and sharp waves leave it all the time, while a click does so once. The start
/// of a drum is not a click, because the drum goes on after it.
pub(super) fn click(heard: &Recording) -> Click {
    let mut worst = Click::default();
    for side in [&heard.left, &heard.right] {
        let bends = side.windows(3).map(|s| (s[0] - 2.0 * s[1] + s[2]).abs());
        let bends: Vec<_> = bends.collect();
        let largest = |bends: &[f32]| bends.iter().copied().fold(0.0, f32::max);
        let cells: Vec<_> = bends.chunks(CELL).map(largest).collect();
        for (cell, &size) in cells.iter().enumerate() {
            if size < SMALLEST || cell < NEAR || cell + NEAR >= cells.len() {
                continue;
            }
            // The cells next to it may hold a part of the click itself.
            let before = largest(&cells[cell - NEAR..cell - 1]);
            let after = largest(&cells[cell + 2..=cell + NEAR]);
            let contrast = size / before.max(after).max(1e-7);
            if contrast > worst.contrast {
                worst = Click {
                    contrast,
                    at: (cell * CELL) as f64 / f64::from(SAMPLE_RATE),
                };
            }
        }
    }
    worst
}
