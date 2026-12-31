use std::{array, f32::consts::PI, f64::consts::TAU, mem, sync::LazyLock};

use serde::{Deserialize, Serialize};

use super::ease;
use crate::audio::Rate;

/// One table for each octave of pitch. The richest has 256 harmonics, which reach 12 kHz at the
/// lowest notes.
const LEVELS: usize = 9;

/// Points of the cycle in each table: 16 for the highest harmonic of the richest one.
const POINTS: usize = 4096;

/// Octaves over which a table gives way to the next darker one, before its highest harmonic
/// reaches half the sample rate.
const FADE: f32 = 0.25;

/// A narrower pulse would be all treble, and one without any width has no sound that could be
/// brought up to its level.
const NARROWEST: f32 = 0.05;

/// The tables of all waveforms.
///
/// They are computed when they are first needed, which allocates 300 KB. An engine has to ask for
/// them before it plays.
pub(crate) static WAVES: LazyLock<Waves> = LazyLock::new(Waves::new);

pub(crate) struct Waves {
    sawtooth: Wave,
    triangle: Wave,
}

/// One cycle of a waveform, with 1, 2, 4 and up to 256 of its harmonics.
type Wave = [Box<Table>; LEVELS];

/// The first point follows again after the last one, so that every point has a next one.
type Table = [f32; POINTS + 1];

/// What an [`Oscillator`] plays at one moment.
///
/// The waveforms can sound together. The strength of each is that of its fundamental, which has
/// the same phase in all of them and does not change with the width of the pulse.
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
pub(crate) struct Tone {
    pub(crate) hertz: f32,
    /// Every harmonic, the nth 1/n as strong as the first.
    pub(crate) sawtooth: f32,
    /// Odd harmonics, the nth 1/n² as strong as the first.
    pub(crate) triangle: f32,
    /// The harmonics that its width leaves.
    pub(crate) pulse: f32,
    /// Share of the cycle that the pulse is high, from 0.05 to 0.5, which is a square.
    pub(crate) pulse_width: f32,
}

/// A sawtooth, a triangle and a pulse without the harmonics that would fold back at half the
/// sample rate.
///
/// It reads tables, one for each octave. Harmonics are exact up to 10 kHz and end somewhere above
/// that. Each second of a sawtooth or a triangle costs about 0.07 ms in WebAssembly, and of a pulse
/// 0.12 ms. It is twice that for a quarter of all pitches, where one table gives way to another.
///
/// Two of them a fraction of a hertz apart sway n times as fast in their nth harmonic.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct Oscillator {
    /// Position in the cycle, which takes up the whole range of the number and so wraps by itself.
    phase: u64,
    /// The tone at the last sample rendered.
    tone: Tone,
}

/// Positions in the cycle over a stretch of samples, in the unit of [`Oscillator::phase`].
#[derive(Clone, Copy)]
struct Course {
    phase: u64,
    /// The way to the next sample, and how much it changes with each.
    turn: u64,
    bend: u64,
}

impl Oscillator {
    /// An oscillator at a place in its cycle, from 0 to 1, that goes on from this tone. Without
    /// strengths, it goes on from silence.
    pub(crate) fn new(phase: f64, tone: Tone) -> Self {
        Self {
            phase: cycles(phase),
            tone,
        }
    }

    /// A silent one at the same place in the cycle.
    pub(crate) fn in_step(&self) -> Self {
        Self {
            phase: self.phase,
            tone: Tone {
                sawtooth: 0.0,
                triangle: 0.0,
                pulse: 0.0,
                ..self.tone
            },
        }
    }

    /// Adds the next samples. Meanwhile the tone moves in a straight line to its new value.
    pub(crate) fn render(&mut self, tone: Tone, rate: Rate, out: &mut [f32]) {
        let ends = [mem::replace(&mut self.tone, tone), tone];
        let samples = out.len() as f64;
        let turns = ends.map(|tone| f64::from(tone.hertz) / f64::from(rate.hertz()));
        let bend = cycles((turns[1] - turns[0]) / samples);
        // A distance ahead of the phase that may change on the way.
        let course = |ahead: [f32; 2]| {
            let [from, to] = ahead.map(f64::from);
            Course {
                phase: self.phase.wrapping_add(cycles(from)),
                turn: cycles(turns[0] + (to - from) / samples),
                bend,
            }
        };
        let Waves { sawtooth, triangle } = &*WAVES;
        let shares = ends.map(|tone| shares(tone.hertz, rate));
        let mut add = |wave: &Wave, course, gains: [f32; 2]| {
            let silent = |gains: [f32; 2]| gains.iter().all(|gain| gain.abs() <= 0.0);
            if silent(gains) {
                return;
            }
            for (level, table) in wave.iter().enumerate() {
                let gains = array::from_fn(|end| gains[end] * shares[end][level]);
                if !silent(gains) {
                    add(table, course, gains, out);
                }
            }
        };
        let own = course([0.0; 2]);
        add(sawtooth, own, ends.map(|tone| tone.sawtooth));
        add(triangle, own, ends.map(|tone| tone.triangle));
        // A pulse is a sawtooth less a later one. Around a quarter of a cycle ahead, its
        // fundamental falls on that of the others.
        let widths = ends.map(|tone| tone.pulse_width.max(NARROWEST));
        let gains = array::from_fn(|end| ends[end].pulse / (2.0 * (PI * widths[end]).sin()));
        let early = course(widths.map(|width| 0.25 - width / 2.0));
        let late = course(widths.map(|width| 0.25 + width / 2.0));
        add(sawtooth, early, gains);
        add(sawtooth, late, gains.map(|gain| -gain));
        self.phase = own.after(out.len());
    }
}

impl Course {
    /// The position after some samples.
    fn after(self, samples: usize) -> u64 {
        let samples = samples as u64;
        let bends = samples * samples.saturating_sub(1) / 2;
        self.phase
            .wrapping_add(self.turn.wrapping_mul(samples))
            .wrapping_add(self.bend.wrapping_mul(bends))
    }
}

impl Waves {
    fn new() -> Self {
        let sine: Vec<_> = (0..POINTS)
            .map(|point| (TAU * point as f64 / POINTS as f64).sin())
            .collect();
        // The sum of sines with these amplitudes, copied each time their number has doubled.
        let wave = |strength: fn(usize) -> f64| {
            let mut sum = vec![0.0; POINTS + 1];
            array::from_fn(|level| {
                for harmonic in (1 << level) / 2 + 1..=1 << level {
                    for (point, sum) in sum.iter_mut().enumerate() {
                        *sum += strength(harmonic) * sine[harmonic * point % POINTS];
                    }
                }
                Box::new(array::from_fn(|point| sum[point] as f32))
            })
        };
        Self {
            sawtooth: wave(|harmonic| 1.0 / harmonic as f64),
            triangle: wave(|harmonic| match harmonic % 4 {
                1 => (harmonic as f64).powi(-2),
                3 => -(harmonic as f64).powi(-2),
                _ => 0.0,
            }),
        }
    }
}

/// The share of each table in the sound at a frequency.
fn shares(hertz: f32, rate: Rate) -> [f32; LEVELS] {
    // Octaves up to half the sample rate. The highest harmonic of each table is one octave above
    // that of the table before.
    let octaves = (rate.hertz() as f32 / 2.0 / hertz).log2();
    let level = (octaves as usize).min(LEVELS - 1);
    let darker = ease((1.0 - (octaves - level as f32) / FADE).clamp(0.0, 1.0));
    let mut shares = [0.0; LEVELS];
    shares[level] = 1.0 - darker;
    shares[level.saturating_sub(1)] += darker;
    shares
}

/// A part of a cycle in the unit of [`Oscillator::phase`], where one step back is the same as the
/// rest of the cycle ahead.
fn cycles(share: f64) -> u64 {
    (share.rem_euclid(1.0) * 2.0_f64.powi(64)) as u64
}

/// Adds a table to the samples, with a gain that moves in a straight line.
fn add(table: &Table, course: Course, [from, to]: [f32; 2], out: &mut [f32]) {
    /// The bits below those that say which point it is. They say how far it is to the next one.
    const BETWEEN: u32 = u32::BITS - POINTS.ilog2();
    let Course {
        mut phase,
        mut turn,
        bend,
    } = course;
    let step = (to - from) / out.len() as f32;
    let mut gain = from;
    for out in out {
        // The upper half of the phase is as precise as the samples. The size of a `usize` must not
        // matter here, because it has 64 bits where the tests run and 32 in WebAssembly.
        let place = (phase >> u32::BITS) as u32;
        let point = (place >> BETWEEN) as usize;
        let between = (place % (1 << BETWEEN)) as f32 / (1 << BETWEEN) as f32;
        let (here, next) = (table[point], table[point + 1]);
        gain += step;
        *out += (here + (next - here) * between) * gain;
        phase = phase.wrapping_add(turn);
        turn = turn.wrapping_add(bend);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        audio::SAMPLE_RATE,
        dsp::{StateVariable, state_variable::FLAT},
        test_sound::{peak, spectrum},
    };

    const SAWTOOTH: Tone = Tone {
        hertz: 0.0,
        sawtooth: 1.0,
        triangle: 0.0,
        pulse: 0.0,
        pulse_width: 0.5,
    };
    const TRIANGLE: Tone = Tone {
        sawtooth: 0.0,
        triangle: 1.0,
        ..SAWTOOTH
    };
    const PULSE: Tone = Tone {
        sawtooth: 0.0,
        pulse: 1.0,
        pulse_width: 0.31,
        ..SAWTOOTH
    };

    /// Amplitude of a harmonic whose fundamental has 1.
    fn strength(tone: Tone, harmonic: u32) -> f64 {
        let n = f64::from(harmonic);
        let half_turn = f64::from(PI * tone.pulse_width);
        let odd = f64::from(harmonic % 2);
        f64::from(tone.sawtooth) / n
            + f64::from(tone.triangle) * odd / (n * n)
            + f64::from(tone.pulse) * ((n * half_turn).sin() / half_turn.sin()).abs() / n
    }

    #[test]
    fn has_the_harmonics_of_each_waveform_and_nothing_else() {
        const LENGTH: usize = 1 << 16;
        const HERTZ_PER_BIN: f32 = SAMPLE_RATE as f32 / LENGTH as f32;
        // Whole numbers of cycles, odd so that what folds back falls between the harmonics. At the
        // second and the fifth, one table gives way to another.
        for cycles in [67, 245, 601, 1367, 3723, 5743] {
            for wave in [SAWTOOTH, TRIANGLE, PULSE] {
                let hertz = cycles as f32 * HERTZ_PER_BIN;
                let tone = Tone { hertz, ..wave };
                let mut heard = vec![0.0; LENGTH];
                Oscillator::new(0.3, tone).render(tone, Rate::CLOCK, &mut heard);
                // Relative to a sine of amplitude 1.
                let full = (LENGTH as f64 / 2.0).powi(2);
                let power = spectrum(&heard).into_iter().map(|power| power / full);
                let power: Vec<_> = power.collect();

                for harmonic in 1..=(10_000.0 / hertz) as usize {
                    let expected = strength(tone, harmonic as u32);
                    let level = power[harmonic * cycles].sqrt();
                    let near = (level - expected).abs() < 0.015 * expected + 1e-6;
                    assert!(near, "{tone:?} {harmonic}: {level} for {expected}");
                }
                // The window spreads each harmonic to its neighbours.
                let audible = power[..(20_000.0 / HERTZ_PER_BIN) as usize].iter();
                let between = audible
                    .enumerate()
                    .filter(|(bin, _)| (2..cycles - 1).contains(&(bin % cycles)));
                let unwanted = between.fold(0.0, |most: f64, (_, &power)| most.max(power));
                let unwanted = 10.0 * unwanted.log10();
                assert!(unwanted < -90.0, "{tone:?}: {unwanted}");
            }
        }
    }

    #[test]
    fn treble_does_not_jump_between_neighbouring_pitches() {
        // A hundredth of an octave apart, over the whole range.
        let shares: Vec<_> = (0..900)
            .map(|step| shares(40.0 * (step as f32 / 100.0).exp2(), Rate::CLOCK))
            .collect();
        for pair in shares.windows(2) {
            let change = pair[0].iter().zip(pair[1]).map(|(a, b)| (a - b).abs());
            assert!(change.sum::<f32>() < 0.15, "{pair:?}");
        }
    }

    #[test]
    fn moving_tone_follows_the_exact_one() {
        // It begins without a sound.
        let mut from = Tone {
            hertz: 200.0,
            pulse_width: 0.5,
            ..Tone::default()
        };
        let mut oscillator = Oscillator::new(0.0, from);
        let mut filters = [(); 2].map(|()| StateVariable::new(1_000.0, FLAT, Rate::CLOCK));
        let mut cycles = 0.0;
        let mut time = 0;
        for samples in [128, 1, 37, 90].into_iter().cycle().take(500) {
            // An octave up in half a second, while a sawtooth becomes a triangle and a pulse
            // that gets narrower.
            time += samples;
            let way = (time as f32 / 24_000.0).min(1.0);
            let to = Tone {
                hertz: 200.0 * way.exp2(),
                sawtooth: 1.0 - way,
                triangle: way,
                pulse: way,
                pulse_width: 0.5 - 0.25 * way,
            };
            let mut difference = vec![0.0; samples];
            oscillator.render(to, Rate::CLOCK, &mut difference);
            for (sample, difference) in difference.iter_mut().enumerate() {
                let line = |from: f32, to: f32, sample: usize| {
                    f64::from(from) + f64::from(to - from) * sample as f64 / samples as f64
                };
                // Strengths arrive at their value with the last sample.
                let sawtooth = line(from.sawtooth, to.sawtooth, sample + 1);
                let triangle = line(from.triangle, to.triangle, sample + 1);
                let pulse = line(from.pulse, to.pulse, sample + 1);
                let half_turn = line(from.pulse_width, to.pulse_width, sample) * TAU / 2.0;
                for n in (1..=60).map(f64::from) {
                    let width = (n * half_turn).sin() / half_turn.sin();
                    // Every other odd harmonic of a triangle is upside down.
                    let corner = (n * TAU / 4.0).sin() / n;
                    let exact = (sawtooth + triangle * corner) * (TAU * n * cycles).sin()
                        - pulse * width * (TAU * n * (cycles + 0.25)).cos();
                    *difference -= (exact / n) as f32;
                }
                cycles += line(from.hertz, to.hertz, sample) / f64::from(SAMPLE_RATE);
            }
            from = to;
            // The exact one ends at another harmonic, high above what is compared.
            for difference in &mut difference {
                for filter in &mut filters {
                    *difference = filter.low([*difference, 0.0])[0];
                }
            }
            let error = peak(&difference);
            assert!(error < 1e-4, "{error} at {time}");
        }
    }
}
