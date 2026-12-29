//! Sound that is lost or starts to pulse when both sides meet in one speaker.
//!
//! Sides that have nothing to do with each other, as those of a reverb, lose 3 dB on the whole, but a
//! single tone can lose anything from nothing to all of it for a moment: one in ten moments loses
//! more than 10 dB. The same happens at every place in a room, so only what lasts counts here, and
//! only pulses that neither side has.

use std::ops::Range;

use super::partials::{FRAMES, Tone, mean};
use soundscape_engine::{
    audio::SAMPLE_RATE,
    test_sound::{Recording, ear, stereo_spectrum},
};

fn decibels(power: f64) -> f64 {
    10.0 * power.max(1e-20).log10()
}

/// The octaves of an element, and the element as a whole, with what they lose over the whole
/// recording: the middle of the octave and decibels. What is heard too briefly is left out: the end of
/// one note in a reverb is a single tone, whose sides can be opposite by chance.
pub(super) fn lost_octaves(heard: &Recording) -> Vec<(Option<f64>, f64)> {
    const WINDOW: usize = 1 << 13;
    const OCTAVES: usize = 9;
    const LOWEST: f64 = 40.0;
    /// Windows that share most of the power: 2 seconds, as in three strokes of a bell.
    const LASTING: f64 = 12.0;
    let mono = heard.mono().left;
    let nothing = vec![0.0; WINDOW];
    // Power on two speakers and on one in each window.
    let mut moments = Vec::new();
    for start in (0..(mono.len() + 1).saturating_sub(WINDOW)).step_by(WINDOW) {
        let window = start..start + WINDOW;
        let both = stereo_spectrum([&heard.left[window.clone()], &heard.right[window.clone()]]);
        let one = stereo_spectrum([&mono[window], &nothing]);
        let mut powers = [[0.0; 2]; OCTAVES];
        for (bin, (both, one)) in both.into_iter().zip(one).enumerate().skip(1) {
            let hertz = bin as f64 * f64::from(SAMPLE_RATE) / WINDOW as f64;
            let octave = (hertz / LOWEST).log2();
            if (0.0..OCTAVES as f64).contains(&octave) {
                let weight = ear(hertz).powi(2);
                let powers = &mut powers[octave as usize];
                powers[0] += both * weight;
                // The mean of the middle and of silence is half of the middle.
                powers[1] += one * weight * 2.0;
            }
        }
        moments.push(powers);
    }
    // How strong some octaves are, for how many windows, and what they lose.
    let measure = |octaves: Range<usize>| {
        let [mut both, mut one, mut squares] = [0.0; 3];
        for powers in &moments {
            let moment: f64 = powers[octaves.clone()].iter().map(|powers| powers[0]).sum();
            both += moment;
            one += powers[octaves.clone()]
                .iter()
                .map(|powers| powers[1])
                .sum::<f64>();
            squares += moment.powi(2);
        }
        (both, both.powi(2) / squares, decibels(both) - decibels(one))
    };
    let (all, lasting, lost) = measure(0..OCTAVES);
    let octaves = (0..OCTAVES).filter_map(|octave| {
        let (power, lasting, lost) = measure(octave..octave + 1);
        let middle = LOWEST * (octave as f64 + 0.5).exp2();
        // Less than a hundredth of the power is covered by the rest.
        (power > 0.01 * all && lasting > LASTING).then_some((Some(middle), lost))
    });
    let every = (lasting > LASTING).then_some((None, lost));
    octaves.chain(every).collect()
}

/// What happens to one pitch on one speaker, over all the time in which it is heard.
#[derive(Debug, Clone, Copy)]
pub(super) struct Folded {
    pub(super) hertz: f64,
    /// When it is strongest, in seconds from the start of the recording.
    pub(super) at: f64,
    /// Decibels that it loses on the whole, unless it is heard too briefly to say.
    pub(super) loss: Option<f64>,
    /// Decibels by which it usually goes down and comes back, more than on either side, unless it
    /// is heard too briefly to say.
    pub(super) pulse: Option<f64>,
}

/// Levels that are taken together to find pulses: 0.1 seconds.
const MOMENT: usize = FRAMES / 10;

/// Windows in which a pitch has to be heard before it can be said to be lost, and to pulse. In fewer,
/// a tone with two unrelated sides looks the same by chance.
const LOSS_WINDOWS: usize = 3;
const PULSE_WINDOWS: usize = 6;

/// Compares every pitch on one speaker with the same on two.
pub(super) fn folded(tones: &[Vec<Tone>]) -> Vec<Folded> {
    let mut pitches: Vec<Vec<&Tone>> = Vec::new();
    for tone in tones.iter().flatten().filter(|tone| tone.purity > 0.3) {
        let is_same = |pitch: &&mut Vec<&Tone>| (pitch[0].hertz / tone.hertz).log2().abs() < 0.02;
        match pitches.iter_mut().find(is_same) {
            Some(pitch) => pitch.push(tone),
            None => pitches.push(vec![tone]),
        }
    }
    let power = |tone: &Tone| (ear(tone.hertz) * mean(&tone.stereo())).powi(2);
    let whole = |pitch: &Vec<&Tone>| pitch.iter().map(|tone| power(tone)).sum::<f64>();
    let loudest = pitches.iter().map(whole).fold(0.0, f64::max);
    let heard = pitches.iter().filter(|pitch| whole(pitch) > 0.01 * loudest);
    let folded = heard.map(|pitch| {
        let strongest = pitch.iter().max_by(|a, b| power(a).total_cmp(&power(b)));
        let strongest = strongest.expect("a pitch has a tone");
        let [both, one] = [Tone::stereo, Tone::mono].map(|levels| {
            let powers = pitch.iter().map(|tone| mean(&levels(tone)).powi(2));
            decibels(powers.sum())
        });
        // Where it is quieter, the end of a note would count as a dip.
        let steady = pitch
            .iter()
            .filter(|tone| power(tone) > 0.1 * power(strongest));
        let dips: Vec<_> = steady
            .map(|tone| tone.ways().map(|levels| dip(&levels)))
            .collect();
        let [one_dips, left, right] =
            [0, 1, 2].map(|way| dips.iter().map(|dips| dips[way]).sum::<f64>() / dips.len() as f64);
        Folded {
            hertz: strongest.hertz,
            at: strongest.start,
            loss: (pitch.len() >= LOSS_WINDOWS).then_some(both - one),
            pulse: (dips.len() >= PULSE_WINDOWS).then_some(one_dips - left.max(right)),
        }
    });
    folded.collect()
}

/// Decibels of the deepest valley in some levels between higher ones on both sides.
fn dip(levels: &[f64]) -> f64 {
    let moments = levels.as_chunks::<MOMENT>().0;
    let levels: Vec<_> = moments
        .iter()
        .map(|moment| 2.0 * decibels(mean(moment)))
        .collect();
    let highest = |levels: &[f64]| levels.iter().copied().fold(f64::MIN, f64::max);
    let depths = levels
        .iter()
        .enumerate()
        .map(|(at, level)| highest(&levels[..=at]).min(highest(&levels[at..])) - level);
    depths.fold(0.0, f64::max)
}
