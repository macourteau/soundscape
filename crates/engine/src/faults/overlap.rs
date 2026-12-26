//! Notes that pile up where one ends and the next begins.

use crate::{audio::SAMPLE_RATE, test_sound::Recording};

/// Levels in one second, and how many of these steps each is measured over: 0.2 seconds, ten cycles
/// of the lowest bass.
const RATE: usize = 20;
const HOP: usize = SAMPLE_RATE as usize / RATE;
const SPAN: usize = 4;

/// Steps after the start of a note in which it is as loud as it gets: 2 seconds. The attack of a slow
/// bass takes about one.
const ATTACK: usize = 2 * RATE;

/// Steps after the start of a note before which nothing can be said about it: 0.5 seconds.
const HEARD: usize = RATE / 2;

/// How much a note adds to what sounds already.
#[derive(Debug, Clone, Copy)]
pub(super) struct Overlap {
    /// Decibels by which all notes together get louder than every second of them or than the
    /// others, whichever gets louder. Where a note takes over from another one in step, both are
    /// quieter than their sum for a moment, and still nothing piles up.
    pub(super) excess: f64,
    /// Decibels by which the level rises above that before the note.
    pub(super) rise: f64,
}

/// Mean power of 0.2 seconds, 20 times a second.
fn powers(heard: &Recording) -> Vec<f64> {
    let power = |side: &[f32]| side.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>();
    let [left, right] = [&heard.left, &heard.right].map(|side| side.as_chunks::<HOP>().0);
    let short: Vec<_> = left
        .iter()
        .zip(right)
        .map(|(left, right)| power(left) + power(right))
        .collect();
    let long = short.windows(SPAN).map(|part| part.iter().sum::<f64>());
    long.map(|sum| sum / (2 * SPAN * HOP) as f64).collect()
}

fn decibels(power: f64) -> f64 {
    10.0 * power.max(1e-12).log10()
}

/// What a note that begins at some second does to the notes that sound already. `halves` hold every
/// second note each, so the note is in one of them and the one before it in the other.
pub(super) fn overlap(all: &Recording, halves: &[Recording; 2], second: f64) -> Option<Overlap> {
    let start = (second * RATE as f64) as usize;
    let from = start.checked_sub(SPAN)?;
    if (start + HEARD) * HOP > all.left.len() {
        return None;
    }
    let part = |heard: &Recording| {
        let end = ((start + ATTACK) * HOP).min(heard.left.len());
        powers(&heard.samples(from * HOP..end))
    };
    let all = part(all);
    let [one, other] = halves.each_ref().map(part);
    let alone = one.iter().chain(&other).copied().fold(0.0, f64::max);
    let highest = all.iter().copied().fold(0.0, f64::max);
    Some(Overlap {
        excess: decibels(highest) - decibels(alone),
        rise: decibels(highest) - decibels(*all.first()?),
    })
}
