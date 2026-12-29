//! Finds the tones in a recording and follows their levels.

use std::f64::consts::{LN_2, TAU};

use soundscape_engine::{
    audio::SAMPLE_RATE,
    test_sound::{Recording, ear, stereo_spectrum},
};

/// Tones above 5 kHz are not followed, which makes a quarter of the samples enough.
const THINNING: usize = 4;
const RATE: f64 = SAMPLE_RATE as f64 / THINNING as f64;
const LOWEST: f64 = 35.0;
const HIGHEST: f64 = 5_000.0;

/// Samples of a window in which tones are found: 2.7 seconds. Tones that last are found in it 0.4 Hz
/// from each other.
const WINDOW: usize = 1 << 15;

/// Levels in one second. Two tones on either side of another make it waver up to 100 times a second,
/// which fewer levels would show as something slower.
pub(super) const FRAMES: usize = 200;
const HOP: usize = RATE as usize / FRAMES;

/// Samples that each level is measured over: 40 ms. It hears everything within about 25 Hz of a
/// tone as part of it, as an ear does, so tones that beat are one whose level wavers.
const REACH: usize = 8 * HOP;

/// The same in seconds.
pub(super) const SPAN: f64 = REACH as f64 / RATE;

/// Levels before and after a window that are measured as well, so that filters can start up: 0.5
/// seconds.
pub(super) const MARGIN: usize = FRAMES / 2;

/// A recording from which tones can be read.
pub(super) struct Tones {
    sides: [Vec<f32>; 2],
}

/// One tone during one window.
#[derive(Debug, Clone)]
pub(super) struct Tone {
    pub(super) hertz: f64,
    /// The first sample of its window.
    window: usize,
    /// Seconds from the start of the recording to the first level.
    pub(super) start: f64,
    /// Its place in the cycle and its size on both sides, as complex numbers.
    pub(super) sides: Vec<[[f64; 2]; 2]>,
    /// How much of what is near the tone is the tone itself, from 0 to 1.
    pub(super) purity: f64,
    /// The same together with the strongest other tone near it. Noise is left out of both.
    pub(super) lines: f64,
    /// The noise that is as far away again on both sides, as a share of all that is near, from 0
    /// to 1.
    pub(super) beyond: f64,
}

impl Tones {
    pub(super) fn new(heard: &Recording) -> Self {
        Self {
            sides: [&heard.left, &heard.right].map(|side| thin(side)),
        }
    }

    /// The starts of windows that overlap by half, in samples. There is a margin around each.
    fn windows(&self) -> impl Iterator<Item = usize> {
        let margin = MARGIN * HOP;
        let last = self.sides[0].len().saturating_sub(WINDOW + margin);
        (margin..=last).step_by(WINDOW / 2)
    }

    /// The strongest tones of every window: the outer list has one entry for each.
    pub(super) fn find(&self, most: usize) -> Vec<Vec<Tone>> {
        self.windows()
            .map(|start| {
                let sides = [0, 1].map(|side| &self.sides[side][start..start + WINDOW]);
                let peaks = peaks(&stereo_spectrum(sides), most);
                peaks
                    .into_iter()
                    .map(|peak| Tone {
                        hertz: peak.hertz,
                        purity: peak.purity,
                        lines: peak.lines,
                        beyond: peak.beyond,
                        window: start,
                        start: (start - MARGIN * HOP + REACH / 2) as f64 / RATE,
                        sides: self.follow(peak.hertz, start),
                    })
                    .collect()
            })
            .collect()
    }

    /// The same frequency at the same time as a tone of another recording.
    pub(super) fn again(&self, tone: &Tone) -> Tone {
        Tone {
            sides: self.follow(tone.hertz, tone.window),
            ..*tone
        }
    }

    /// The sound around a frequency during the window that starts here, and in its margins.
    fn follow(&self, hertz: f64, start: usize) -> Vec<[[f64; 2]; 2]> {
        let turns: [[f32; REACH]; 2] = [0.0, 0.25].map(|quarter| {
            std::array::from_fn(|i| {
                let window = 1.0 - (TAU * (i as f64 + 0.5) / REACH as f64).cos();
                let turns = hertz * i as f64 / RATE + quarter;
                ((turns * TAU).cos() * window * 2.0 / REACH as f64) as f32
            })
        });
        let margin = MARGIN * HOP;
        (start - margin..=start + WINDOW + margin - REACH)
            .step_by(HOP)
            .map(|at| {
                let near = self.sides.each_ref().map(|side| &side[at..at + REACH]);
                near.map(|near| turns.each_ref().map(|turns| product(near, turns)))
            })
            .collect()
    }
}

/// The sum of the products of two lists. Eight sums side by side use vector instructions.
fn product(a: &[f32], b: &[f32]) -> f64 {
    const LANES: usize = 8;
    let mut sums = [0.0_f32; LANES];
    for (a, b) in a
        .as_chunks::<LANES>()
        .0
        .iter()
        .zip(b.as_chunks::<LANES>().0)
    {
        for (sum, (a, b)) in sums.iter_mut().zip(a.iter().zip(b)) {
            *sum += a * b;
        }
    }
    sums.iter().sum::<f32>().into()
}

/// The root of the mean power of some levels.
pub(super) fn mean(levels: &[f64]) -> f64 {
    (levels.iter().map(|level| level * level).sum::<f64>() / levels.len() as f64).sqrt()
}

impl Tone {
    fn levels(&self, level: impl Fn([[f64; 2]; 2]) -> f64) -> Vec<f64> {
        self.sides.iter().map(|&sides| level(sides)).collect()
    }

    /// Its level on both speakers together: the root of the mean power of both sides.
    pub(super) fn stereo(&self) -> Vec<f64> {
        self.levels(|[[a, b], [c, d]]| ((a * a + b * b + c * c + d * d) / 2.0).sqrt())
    }

    /// Its level on one speaker, which plays half of the sum of the sides.
    pub(super) fn mono(&self) -> Vec<f64> {
        self.levels(|[left, right]| {
            f64::midpoint(left[0], right[0]).hypot(f64::midpoint(left[1], right[1]))
        })
    }

    /// Its level on each side.
    pub(super) fn sides(&self) -> [Vec<f64>; 2] {
        [0, 1].map(|side| self.levels(|sides| sides[side][0].hypot(sides[side][1])))
    }

    /// Its level on one speaker, on the left and on the right.
    pub(super) fn ways(&self) -> [Vec<f64>; 3] {
        let [left, right] = self.sides();
        [self.mono(), left, right]
    }
}

/// Every fourth sample behind a filter that takes away what could fold back below 5 kHz.
fn thin(samples: &[f32]) -> Vec<f32> {
    const TAPS: usize = 64;
    let corner = 6_000.0 / f64::from(SAMPLE_RATE);
    let taps: [f32; TAPS] = std::array::from_fn(|i| {
        let from_middle = i as f64 - (TAPS as f64 - 1.0) / 2.0;
        let angle = TAU * corner * from_middle;
        let window = 0.5 - 0.5 * (TAU * (i as f64 + 0.5) / TAPS as f64).cos();
        (2.0 * corner * angle.sin() / angle * window) as f32
    });
    let (whole, _) = samples.as_chunks::<THINNING>();
    (0..whole.len())
        .map(|i| {
            let start = (i * THINNING + THINNING / 2).saturating_sub(TAPS / 2);
            let near = &samples[start..(start + TAPS).min(samples.len())];
            product(near, &taps[..near.len()]) as f32
        })
        .collect()
}

/// The top of a tone in a spectrum. See [`Tone`] for the rest.
struct Peak {
    hertz: f64,
    purity: f64,
    lines: f64,
    beyond: f64,
}

/// The strongest tones for an ear, at least 1.5 semitones apart.
fn peaks(spectrum: &[f64], most: usize) -> Vec<Peak> {
    const STEP: f64 = RATE / WINDOW as f64;
    /// Bins on each side of a top that belong to it, and those that sound together with it: 1.5
    /// and 25 Hz.
    const OWN: usize = (1.5 / STEP) as usize;
    const NEAR: usize = (25.0 / STEP) as usize;
    let weighted = |at: usize| spectrum[at] * ear(at as f64 * STEP).powi(2);
    let is_top = |&at: &usize| spectrum[at] >= spectrum[at - 1] && spectrum[at] > spectrum[at + 1];
    let bins = (LOWEST / STEP) as usize..(HIGHEST / STEP) as usize;
    let mut tops: Vec<_> = bins.filter(is_top).collect();
    tops.sort_by(|&a, &b| weighted(b).total_cmp(&weighted(a)));
    let mut found: Vec<Peak> = Vec::new();
    for at in tops {
        let hertz = at as f64 * STEP;
        let is_apart = |other: &Peak| (hertz / other.hertz).log2().abs() > 0.125;
        if !found.iter().all(is_apart) {
            continue;
        }
        let near = at - NEAR..=at + NEAR;
        let own = |at: usize| spectrum[at - OWN..=at + OWN].iter().sum::<f64>();
        let all = spectrum[near.clone()].iter().sum::<f64>();
        let others = near.filter(|other| other.abs_diff(at) > 2 * OWN).map(own);
        let purity = own(at) / all;
        let sides = [
            at.saturating_sub(2 * NEAR)..at - NEAR,
            at + NEAR + 1..at + 2 * NEAR + 1,
        ];
        let beyond: f64 = sides.map(|side| noise_in(&spectrum[side])).iter().sum();
        found.push(Peak {
            hertz,
            purity,
            lines: purity + others.fold(0.0, f64::max) / all,
            beyond: (beyond / all).min(1.0),
        });
        if found.len() == most {
            break;
        }
    }
    found
}

/// The power of the noise in a part of a spectrum. A tone in it does not count, because it fills only
/// a few bins and leaves the middle one alone.
fn noise_in(spectrum: &[f64]) -> f64 {
    let mut powers = spectrum.to_vec();
    powers.sort_by(f64::total_cmp);
    // Half of the bins of noise have less than ln 2 of the mean.
    powers[powers.len() / 2] / LN_2 * powers.len() as f64
}
