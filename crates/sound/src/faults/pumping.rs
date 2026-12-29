//! A master that pushes everything down when several elements are loud.

use soundscape_engine::{
    audio::{BLOCK, SAMPLE_RATE},
    test_sound::Recording,
};

/// The deepest quick fall of the gain of the master.
#[derive(Debug, Clone, Copy)]
pub(super) struct Duck {
    /// In decibels.
    pub(super) depth: f64,
    /// Seconds from the start.
    pub(super) at: f64,
}

/// Blocks in which a fall counts as quick: 0.1 seconds. A compressor that holds a mix together
/// moves more slowly or by less.
const QUICK: usize = SAMPLE_RATE as usize / 10 / BLOCK;

/// Compares what comes out of the master with what goes in.
pub(super) fn duck(mix: &Recording, output: &Recording) -> Duck {
    let powers = |heard: &Recording| {
        let power = |side: &[f32]| side.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>();
        let sides = heard.left.chunks(BLOCK).zip(heard.right.chunks(BLOCK));
        sides
            .map(|(left, right)| power(left) + power(right))
            .collect::<Vec<_>>()
    };
    let [before, after] = [mix, output].map(powers);
    let usual = before.iter().sum::<f64>() / before.len() as f64;
    // A gain cannot be read from near silence.
    let gains = before.iter().zip(&after).map(|(&before, &after)| {
        (before > usual * 1e-3).then(|| 10.0 * (after / before).max(1e-12).log10())
    });
    let gains: Vec<_> = gains.collect();
    let falls = gains
        .windows(QUICK)
        .enumerate()
        .filter_map(|(start, gains)| {
            let last = (*gains.last()?)?;
            let highest = gains.iter().flatten().copied().fold(f64::MIN, f64::max);
            Some(Duck {
                depth: highest - last,
                at: ((start + QUICK) * BLOCK) as f64 / f64::from(SAMPLE_RATE),
            })
        });
    let none = Duck {
        depth: 0.0,
        at: 0.0,
    };
    falls.fold(none, |a, b| if b.depth > a.depth { b } else { a })
}
