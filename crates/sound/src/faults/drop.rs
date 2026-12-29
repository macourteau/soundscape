//! Tones that ring and suddenly lose their level.

use super::partials::FRAMES;

/// The deepest sudden fall of a level.
#[derive(Debug, Clone, Copy)]
pub(super) struct Drop {
    /// In decibels, without what the tone was losing by itself.
    pub(super) depth: f64,
    /// What it was losing by itself in the same time.
    by_itself: f64,
    /// Seconds from the first level to its start.
    pub(super) at: f64,
}

/// Levels in the time a sudden fall takes at most: 0.1 seconds.
const FALL: usize = FRAMES / 10;

/// Levels that are compared before and after it: 0.3 seconds. The tone has to ring for as long, and
/// has to stay down for as long.
const AROUND: usize = 3 * FALL;

/// Decibels in one frame that a ringing tone loses at most: 60 in 3 seconds.
const FASTEST: f64 = 20.0 / FRAMES as f64;

fn middle(levels: &[f64]) -> f64 {
    let mut levels = levels.to_vec();
    levels.sort_by(f64::total_cmp);
    levels[levels.len() / 2]
}

/// The deepest sudden fall in these levels from anywhere above a floor.
pub(super) fn drop(levels: &[f64], floor: f64) -> Option<Drop> {
    falls(levels, floor).max_by(|a, b| a.depth.total_cmp(&b.depth))
}

/// The same while the source of the sound rings, and only as far as it does not fall itself.
pub(super) fn drop_beside(levels: &[f64], source: &[f64], floor: f64) -> Option<Drop> {
    let falls = falls(levels, floor).filter_map(|fall| {
        let from = (fall.at * FRAMES as f64).round() as usize - AROUND;
        let around = from..from + 2 * AROUND + FALL;
        let [heard, source] = [levels, source].map(|levels| {
            let levels = &levels[around.clone()];
            [&levels[..AROUND], &levels[AROUND + FALL..]].map(middle)
        });
        let lost = 20.0 * (source[0] / source[1].max(1e-9)).log10();
        // Otherwise the end of an echo falls, which is as sudden as that of its note.
        (source[0] > heard[0] / 4.0).then_some(Drop {
            depth: fall.depth - (lost - fall.by_itself).max(0.0),
            ..fall
        })
    });
    falls.max_by(|a, b| a.depth.total_cmp(&b.depth))
}

fn falls(levels: &[f64], floor: f64) -> impl Iterator<Item = Drop> {
    let levels: Vec<_> = levels
        .iter()
        .map(|level| 20.0 * level.max(1e-9).log10())
        .collect();
    let floor = 20.0 * floor.max(1e-9).log10();
    (0..(levels.len() + 1).saturating_sub(2 * AROUND + FALL)).filter_map(move |start| {
        let levels = &levels[start..start + 2 * AROUND + FALL];
        let (before, rest) = levels.split_at(AROUND);
        let after = &rest[FALL..];
        let third = AROUND / 3;
        // Decibels that the tone loses in one frame before the fall.
        let [first, last] = [&before[..third], &before[AROUND - third..]].map(middle);
        let slope = (first - last) / (AROUND - third) as f64;
        // A stroke rises first, and a tone that dies this fast by itself does not ring.
        let is_ringing = (-3.0 / AROUND as f64..FASTEST).contains(&slope);
        let slope = slope.max(0.0);
        let by_itself = slope * (AROUND + FALL) as f64;
        let depth = middle(before) - middle(after) - by_itself;
        // Most of it has to happen at once.
        let at_once = before[AROUND - 1] - after[0] - slope * (FALL + 1) as f64;
        (is_ringing && middle(before) > floor).then_some(Drop {
            depth: depth.min(at_once * 1.25),
            by_itself,
            at: (start + AROUND) as f64 / FRAMES as f64,
        })
    })
}
