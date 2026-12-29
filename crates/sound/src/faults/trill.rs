//! Tones that tremble.

use std::f64::consts::TAU;

use super::partials::{FRAMES, MARGIN, SPAN};

/// The strongest lasting tremor of a level.
#[derive(Debug, Clone, Copy)]
pub(super) struct Tremor {
    /// How far the level moves up and down, as a share of itself.
    pub(super) depth: f64,
    /// The same in the levels as they were measured, which follow quick tremors only in part.
    pub(super) measured: f64,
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

/// The most times a second that any tremor is looked for.
const QUICKEST: f64 = 24.0;

/// The most times a second that a tone at this frequency can tremble. Two tones farther apart than a
/// third of the band that an ear hears as one place are two tones and not one that trembles, and beyond
/// this many times a second any tone is only rough.
fn fastest(hertz: f64) -> f64 {
    let band = 24.7 * (4.37e-3 * hertz + 1.0);
    (band / 3.0).min(QUICKEST)
}

/// The share of a quick movement that is left in the levels, because each of them is a mean over some
/// time: 0.95 of what moves 6 times a second and 0.6 at 21 times.
fn followed(rate: f64) -> f64 {
    let turns = rate * SPAN;
    let mean = (TAU / 2.0 * turns).sin() / (TAU / 2.0 * turns);
    mean / (1.0 - turns * turns)
}

/// The rates that are looked at together for a tone that can tremble this fast at most. They overlap.
/// A beat lies in one of them, while noise is spread over all and counts for less in each.
fn bands(fastest: f64) -> impl Iterator<Item = [f64; 2]> {
    [[4.0_f64, 16.0], [12.0, QUICKEST]]
        .into_iter()
        .map(move |[low, high]| [low, high.min(fastest)])
        .filter(|[low, high]| low < high)
}

/// A filter for what moves at rates from the first to the second. It is a second long and gives back
/// what the levels have lost.
fn tremor_band([slowest, fastest]: [f64; 2]) -> [f64; 2 * MARGIN + 1] {
    /// Fine enough that the sum repeats only after twice the length of the filter.
    const STEP: f64 = 0.5;
    /// The filter reaches half its height this far beyond the slowest and the fastest.
    const EDGE: f64 = 0.4;
    let steps = ((fastest - slowest + 2.0 * EDGE) / STEP).round() as usize;
    // Never 1 / SPAN, where `followed` has no value.
    let rates = (0..steps).map(|step| slowest - EDGE + STEP * (step as f64 + 0.5));
    let parts: Vec<_> = rates
        .map(|rate| (TAU * rate / FRAMES as f64, 1.0 / followed(rate)))
        .collect();
    std::array::from_fn(|i| {
        let from_middle = i as f64 - MARGIN as f64;
        let window = 0.5 + 0.5 * (TAU / 2.0 * from_middle / (MARGIN + 1) as f64).cos();
        let waves = parts
            .iter()
            .map(|(turn, gain)| gain * (turn * from_middle).cos());
        waves.sum::<f64>() * 2.0 * STEP / FRAMES as f64 * window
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

/// The strongest tremor in these levels of a tone at some frequency, wherever they are above a floor.
pub(super) fn tremor(hertz: f64, levels: &[f64], floor: f64) -> Option<Tremor> {
    let tremors = bands(fastest(hertz)).filter_map(|band| tremor_in(band, levels, floor));
    tremors.max_by(|a, b| a.depth.total_cmp(&b.depth))
}

/// The same with only some rates.
fn tremor_in(band: [f64; 2], levels: &[f64], floor: f64) -> Option<Tremor> {
    let moving = filter(levels, &tremor_band(band));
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
        let depth = sizes.fold(f64::MAX, f64::min);
        let rate = crossings.count() as f64 / 2.0 / (PART * PARTS) as f64 * FRAMES as f64;
        is_heard.then(|| Tremor {
            depth,
            measured: depth * followed(rate.clamp(1.0, QUICKEST)),
            rate,
            at: (start + MARGIN) as f64 / FRAMES as f64,
        })
    });
    tremors.max_by(|a, b| a.depth.total_cmp(&b.depth))
}
