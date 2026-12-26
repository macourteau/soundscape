//! Tones that tremble.

use std::f64::consts::TAU;

use super::partials::{FRAMES, MARGIN};

/// The strongest lasting tremor of a level.
#[derive(Debug, Clone, Copy)]
pub(super) struct Tremor {
    /// How far the level moves up and down, as a share of itself.
    pub(super) depth: f64,
    /// How many times a second.
    pub(super) rate: f64,
    /// Seconds from the first level to its start.
    pub(super) at: f64,
}

/// Levels in the shortest part of a tremor that is judged: 0.3 seconds, a little more than a cycle at
/// 4 Hz.
const PART: usize = FRAMES * 3 / 10;

/// Parts that all have to tremble. A single stroke or the start of a note moves the level quickly
/// once, and does not go on for 1.5 seconds.
const PARTS: usize = 5;

/// A filter for what moves 4 to 16 times a second. It is a second long.
fn tremor_band() -> [f64; 2 * MARGIN + 1] {
    let low_pass = |hertz: f64, i: usize| {
        let from_middle = i as f64 - MARGIN as f64;
        let turn = 2.0 * hertz / FRAMES as f64;
        if i == MARGIN {
            turn
        } else {
            (TAU / 2.0 * turn * from_middle).sin() / (TAU / 2.0 * from_middle)
        }
    };
    std::array::from_fn(|i| {
        let window =
            0.5 + 0.5 * (TAU / 2.0 * (i as f64 - MARGIN as f64) / (MARGIN + 1) as f64).cos();
        (low_pass(17.0, i) - low_pass(3.6, i)) * window
    })
}

/// The mean over about half a second around each level.
fn mean_around() -> [f64; 2 * MARGIN + 1] {
    std::array::from_fn(|i| {
        let window =
            0.5 + 0.5 * (TAU / 2.0 * (i as f64 - MARGIN as f64) / (MARGIN + 1) as f64).cos();
        window / (MARGIN + 1) as f64
    })
}

fn filter(levels: &[f64], taps: &[f64]) -> Vec<f64> {
    let near = levels.windows(taps.len());
    near.map(|near| near.iter().zip(taps).map(|(a, b)| a * b).sum())
        .collect()
}

/// How far the level comes up again. Between the strokes of a rhythm it only falls, and that has
/// quick parts too.
fn rise(levels: &[f64]) -> f64 {
    let mut lowest = f64::MAX;
    let rises = levels.iter().map(|level| {
        lowest = level.min(lowest);
        level - lowest
    });
    rises.fold(0.0, f64::max)
}

/// The strongest tremor in these levels, wherever they are above a floor.
pub(super) fn tremor(levels: &[f64], floor: f64) -> Option<Tremor> {
    let moving = filter(levels, &tremor_band());
    let mean = filter(levels, &mean_around());
    let shares: Vec<_> = moving
        .iter()
        .zip(&mean)
        .map(|(a, b)| a / b.max(1e-12))
        .collect();
    let starts = (0..(shares.len() + 1).saturating_sub(PART * PARTS)).step_by(PART / 3);
    let tremors = starts.filter_map(|start| {
        let stretch = start..start + PART * PARTS;
        let is_heard = mean[stretch.clone()].iter().all(|&level| level > floor);
        let parts = stretch.clone().step_by(PART).map(|from| from..from + PART);
        let sizes = parts.map(|part| {
            let power = shares[part.clone()]
                .iter()
                .map(|share| share * share)
                .sum::<f64>();
            let size = (2.0 * power / PART as f64).sqrt();
            size.min(rise(&levels[part.start + MARGIN..part.end + MARGIN]) / mean[part.start])
        });
        let crossings = shares[stretch]
            .windows(2)
            .filter(|w| (w[0] < 0.0) != (w[1] < 0.0));
        is_heard.then(|| Tremor {
            depth: sizes.fold(f64::MAX, f64::min),
            rate: crossings.count() as f64 / 2.0 / (PART * PARTS) as f64 * FRAMES as f64,
            at: (start + MARGIN) as f64 / FRAMES as f64,
        })
    });
    tremors.max_by(|a, b| a.depth.total_cmp(&b.depth))
}
