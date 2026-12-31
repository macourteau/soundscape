use std::array;

use serde::{Deserialize, Serialize};

use super::warped;
use crate::audio::{Rate, flush};

/// Sounds filtered side by side.
pub(crate) const VOICES: usize = 4;

/// Low-pass stages in a row.
const STAGES: usize = 4;

/// One value for each sound.
type Lanes = [f32; VOICES];

/// Four resonant low-pass filters, each made of four stages in a loop, as in early synthesizers.
/// They fall by 24 dB per octave.
///
/// Each stage passes on a bent copy of what it holds. Loud sound therefore gets rounder, and its
/// resonance flatter and lower, while quiet sound goes through a plain filter. Resonance takes
/// strength from everything below the cutoff.
///
/// How far a stage bends is taken from where it would be if it went on as before. That leaves
/// equations without a curve, which are solved exactly for each sample, so that no delay in the loop
/// puts the resonance out of tune. The harmonics of a bass come within 0.2 dB of those that the
/// equations of the circuit give.
///
/// The curves would fold sharp edges back from half the sample rate, so two gentle stages an octave
/// higher come before them. A note at 1 kHz with the cutoff at 2 kHz and a drive of 2 then keeps
/// such tones 85 dB below itself.
///
/// The curves are even, but even and odd harmonics together still make a constant, up to a fifth as
/// strong as the sound. A slow high-pass takes it out and leaves what can be heard: the sounds lose 3 dB
/// at 7.6 Hz and 0.15 dB at 41 Hz.
///
/// All four together cost about 2 ms per second of sound, hardly more than one alone, because each
/// stage waits for the one before.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct Ladder {
    /// Cutoff, resonance and drive at the last sample.
    warped: Lanes,
    feedback: f32,
    drive: f32,
    /// What each stage holds.
    gentle: [Lanes; 2],
    stages: [Lanes; STAGES],
    /// How far each stage went in the last half of a step.
    pushes: [Lanes; STAGES],
    /// What the sounds have as a constant.
    average: Lanes,
}

/// What a [`Ladder`] is set to.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LadderSetting {
    cutoff: f32,
    feedback: f32,
    drive: f32,
}

/// How the filter runs at a sample rate.
///
/// Where a stage goes is harder to foresee over a longer step, and the filter would fall to nothing
/// at half of a low rate. Below the rate of the clock it therefore takes several steps for each
/// sample, so that it always runs at about the same pace.
#[derive(Debug, Clone, Copy)]
struct Pace {
    /// Steps for each sample. The input stands still meanwhile.
    steps: u32,
    /// How many of them there are in a second.
    rate: Rate,
    /// Share of the average, which is the constant, that is left after each.
    kept: f32,
}

impl Pace {
    fn new(rate: Rate) -> Self {
        /// Share of the average that is left after a tick.
        const KEPT: f32 = 0.999;
        let steps = (rate.per_tick().recip().round() as u32).max(1);
        let rate = Rate::new(rate.hertz() * steps).unwrap_or(rate);
        Self {
            steps,
            rate,
            kept: KEPT.powf(rate.per_tick().recip() as f32),
        }
    }

    /// The share of the highs that a gentle stage lets through, for each unit of the warped cutoff.
    /// A sample that stands still for some steps has weaker highs, and this makes up for it.
    fn highs(self) -> f32 {
        // The stages are a quarter of a cycle behind the highs, so the squares of both add up.
        2.0 * self.steps as f32 / 6.0_f32.sqrt()
    }
}

impl LadderSetting {
    /// `cutoff` is in hertz. `resonance` is the gain there compared with that of the lowest sound,
    /// as long as nothing is bent. At `drive` 0 nothing is, and at 1 a level of 1 is bent by 3 dB.
    pub(crate) fn new(cutoff: f32, resonance: f32, drive: f32) -> Self {
        // At the cutoff, the four stages turn a tone around and leave a quarter of it, and the
        // gentle ones let 0.8 of it pass.
        let peak = resonance / 0.8;
        Self {
            cutoff,
            feedback: ((4.0 * peak - 1.0) / (1.0 + peak)).max(0.0),
            drive,
        }
    }

    /// The gain of a sine with a level of 1, and nearly that of the fundamental of a richer sound.
    ///
    /// How far each stage bends depends on the level in it, and the other way round. Each step
    /// takes the bends from the levels of the one before. Up to a drive of 4 these few come within
    /// 1 dB of where many would end.
    pub(crate) fn gain(self, hertz: f32) -> f32 {
        const STEPS: usize = 6;
        let ratio = hertz / self.cutoff;
        let entering = 1.0 / (1.0 + ratio * ratio / 4.0);
        // A steady level that bends a stage as far as a sine does has three quarters of its square.
        let push = 0.75 * self.drive * self.drive;
        // Squares of the levels at the entry of the loop and in each stage.
        let mut squares = [0.0; STAGES + 1];
        for _ in 0..STEPS {
            let bends = squares.map(|square: f32| (1.0 + push * square).sqrt());
            // From the last stage back to the entry, as if a level of 1 came out. What a stage
            // passes on and what it keeps for itself add up to what the one before passes on.
            let (mut real, mut imaginary) = (1.0, 0.0);
            squares[STAGES] = 1.0;
            for stage in (0..STAGES).rev() {
                let passed = 1.0 / bends[stage + 1];
                (real, imaginary) = (
                    (real * passed - imaginary * ratio) * bends[stage],
                    (imaginary * passed + real * ratio) * bends[stage],
                );
                squares[stage] = real * real + imaginary * imaginary;
            }
            let input = real + self.feedback;
            let square = entering * entering / (input * input + imaginary * imaginary);
            squares = squares.map(|level| level * square);
        }
        squares[STAGES].sqrt()
    }
}

impl Ladder {
    /// Keeps the low part of the next samples of each sound, which have the same length. Meanwhile
    /// the filters move in a straight line to other settings, which differ in nothing but the
    /// cutoff.
    pub(crate) fn low_pass(
        &mut self,
        settings: [LadderSetting; VOICES],
        rate: Rate,
        mut sounds: [&mut [f32]; VOICES],
    ) {
        let samples = sounds[0].len();
        let pace = Pace::new(rate);
        let end = Self {
            warped: settings.map(|setting| warped(setting.cutoff, pace.rate) as f32),
            feedback: settings[0].feedback,
            drive: settings[0].drive,
            ..Self::default()
        };
        let step = |from: f32, to: f32| (to - from) / samples as f32;
        let warped_step = array::from_fn(|lane| step(self.warped[lane], end.warped[lane]));
        let feedback_step = step(self.feedback, end.feedback);
        let drive_step = step(self.drive, end.drive);
        for sample in 0..samples {
            self.warped = add(self.warped, warped_step);
            self.feedback += feedback_step;
            self.drive += drive_step;
            let input = array::from_fn(|lane| sounds[lane][sample]);
            let mut filtered = [0.0; VOICES];
            for _ in 0..pace.steps {
                filtered = self.next(input, pace);
            }
            for (sound, filtered) in sounds.iter_mut().zip(filtered) {
                sound[sample] = filtered;
            }
        }
        (self.warped, self.feedback, self.drive) = (end.warped, end.feedback, end.drive);
        let stages = self
            .gentle
            .iter_mut()
            .chain(&mut self.stages)
            .chain(&mut self.pushes);
        for held in stages.flatten().chain(&mut self.average) {
            *held = flush(*held);
        }
    }

    /// Filters the next sample of each sound.
    fn next(&mut self, mut input: Lanes, pace: Pace) -> Lanes {
        let Self {
            warped,
            feedback,
            drive,
            gentle,
            stages,
            pushes,
            average,
        } = self;
        let entering: Lanes = array::from_fn(|lane| {
            let double = 2.0 * warped[lane];
            double / (1.0 + double)
        });
        for held in gentle {
            for lane in 0..VOICES {
                let half = (input[lane] - held[lane]) * entering[lane];
                let low = held[lane] + half;
                let high = input[lane] - low;
                held[lane] = low + half;
                input[lane] = if pace.steps > 1 {
                    low + high * pace.highs() * warped[lane]
                } else {
                    low
                };
            }
        }

        // What a stage passes on is its level, divided by its bend.
        let square = *drive * *drive;
        let bend = |level: f32| (1.0 + square * level * level).sqrt();
        // A stage passes on `own`, and `share` of what the one before it passes on.
        let mut bends = [[0.0; VOICES]; STAGES];
        let mut own = [[0.0; VOICES]; STAGES];
        let mut share = [[0.0; VOICES]; STAGES];
        // The same for all stages up to one, from the entry of the loop on.
        let mut held = [0.0; VOICES];
        let mut through = [1.0; VOICES];
        for stage in 0..STAGES {
            for lane in 0..VOICES {
                bends[stage][lane] = bend(stages[stage][lane] + pushes[stage][lane]);
                let open = 1.0 / (bends[stage][lane] + warped[lane]);
                own[stage][lane] = stages[stage][lane] * open;
                share[stage][lane] = warped[lane] * open;
                held[lane] = held[lane] * share[stage][lane] + own[stage][lane];
                through[lane] *= share[stage][lane];
            }
        }

        let mut passed = [0.0; VOICES];
        for lane in 0..VOICES {
            let last = stages[STAGES - 1][lane] + pushes[STAGES - 1][lane];
            let entry = bend(input[lane] - *feedback * last);
            let back = *feedback * bends[STAGES - 1][lane];
            passed[lane] = (input[lane] - back * held[lane]) / (entry + back * through[lane]);
        }
        let mut low = [0.0; VOICES];
        for stage in 0..STAGES {
            for lane in 0..VOICES {
                passed[lane] = own[stage][lane] + share[stage][lane] * passed[lane];
                low[lane] = passed[lane] * bends[stage][lane];
                pushes[stage][lane] = low[lane] - stages[stage][lane];
                stages[stage][lane] = low[lane] + pushes[stage][lane];
            }
        }
        for lane in 0..VOICES {
            average[lane] = average[lane] * pace.kept + low[lane] * (1.0 - pace.kept);
            low[lane] -= average[lane];
        }
        low
    }
}

fn add(a: Lanes, b: Lanes) -> Lanes {
    array::from_fn(|lane| a[lane] + b[lane])
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;
    use crate::{
        audio::{BLOCK, SAMPLE_RATE},
        dsp::{Oscillator, Tone},
        test_sound::{level_at, noise, peak, spectrum},
    };

    /// What each lane makes of the same sound at its own cutoff.
    fn filtered(
        settings: [LadderSetting; VOICES],
        mut sound: impl FnMut(usize) -> f32,
        blocks: usize,
    ) -> [Vec<f32>; VOICES] {
        let mut ladder = Ladder::default();
        let mut heard = [const { Vec::new() }; VOICES];
        for block in 0..blocks {
            let input: [_; BLOCK] = array::from_fn(|index| sound(block * BLOCK + index));
            let mut sounds = [input; VOICES];
            let parts = sounds.each_mut().map(|sound| &mut sound[..]);
            ladder.low_pass(settings, Rate::CLOCK, parts);
            for (heard, sound) in heard.iter_mut().zip(sounds) {
                heard.extend(sound);
            }
        }
        heard
    }

    fn sine(hertz: f64) -> impl Fn(usize) -> f32 {
        move |index| (TAU * hertz * index as f64 / f64::from(SAMPLE_RATE)).sin() as f32
    }

    #[test]
    fn weakens_a_sine_as_predicted_at_any_drive() {
        const CUTOFFS: [f32; VOICES] = [2_000.0, 600.0, 300.0, 100.0];
        for (resonance, drive, tolerance) in [
            (0.7, 0.0, 0.05),
            (1.5, 0.0, 0.05),
            (1.0, 1.5, 0.3),
            (1.3, 3.0, 1.0),
        ] {
            let settings = CUTOFFS.map(|cutoff| LadderSetting::new(cutoff, resonance, drive));
            let heard = filtered(settings, sine(300.0), 300);
            for (lane, heard) in heard.iter().enumerate() {
                let expected = 20.0 * f64::from(settings[lane].gain(300.0)).log10();
                let level = level_at(&heard[19_200..], 300.0);
                assert!(
                    (level - expected).abs() < tolerance,
                    "resonance {resonance}, drive {drive}, cutoff {}: {level} for {expected}",
                    CUTOFFS[lane]
                );
            }
        }
        let clean = LadderSetting::new(300.0, 1.5, 0.0);
        assert!((clean.gain(300.0) / clean.gain(1.0) - 1.5).abs() < 0.001);
    }

    /// The last stage of the circuit, from its own equations in steps so small that the method
    /// does not matter. The two gentle stages come before it.
    fn circuit(cutoff: f64, feedback: f64, drive: f64, sound: impl Fn(f64) -> f64) -> Vec<f32> {
        const FINER: usize = 32;
        let bent = |level: f64| level / (1.0 + (level * drive).powi(2)).sqrt();
        let rate = TAU * cutoff / f64::from(SAMPLE_RATE) / FINER as f64;
        let (mut gentle, mut stages) = ([0.0; 2], [0.0; STAGES]);
        let mut heard = Vec::new();
        for step in 0..24_000 * FINER {
            let mut input = sound(step as f64 / FINER as f64 / f64::from(SAMPLE_RATE));
            for stage in &mut gentle {
                *stage += 2.0 * rate * (input - *stage);
                input = *stage;
            }
            let mut passed = bent(input - feedback * stages[STAGES - 1]);
            for stage in &mut stages {
                *stage += rate * (passed - bent(*stage));
                passed = bent(*stage);
            }
            if step % FINER == 0 {
                heard.push(stages[STAGES - 1] as f32);
            }
        }
        heard
    }

    #[test]
    fn harmonics_are_those_of_the_circuit() {
        const NOTE: f64 = 73.4;
        let sawtooth = |time: f64| {
            let harmonics = (1..100).map(f64::from);
            harmonics.map(|n| (TAU * NOTE * n * time).sin() / n).sum()
        };
        for drive in [1.5, 3.0] {
            let setting = LadderSetting::new(400.0, 1.0, drive);
            let expected = circuit(400.0, setting.feedback.into(), drive.into(), sawtooth);
            let sound = |index| sawtooth(index as f64 / f64::from(SAMPLE_RATE)) as f32;
            let [heard, ..] = filtered([setting; VOICES], sound, 187);
            let constant = heard[7_000..].iter().sum::<f32>() / (heard.len() - 7_000) as f32;
            assert!(constant.abs() < 1e-3, "drive {drive}: {constant}");
            for harmonic in 1..=6 {
                let hertz = NOTE * f64::from(harmonic);
                let [heard, expected] =
                    [&heard, &expected].map(|sound| level_at(&sound[7_000..23_000], hertz));
                assert!(
                    (heard - expected).abs() < 0.2,
                    "drive {drive}, harmonic {harmonic}: {heard} for {expected}"
                );
            }
        }
    }

    #[test]
    fn bright_and_loud_notes_leave_nothing_between_their_harmonics() {
        const LENGTH: usize = 1 << 16;
        /// Bins from one harmonic to the next, which puts the note at 1 kHz.
        const APART: usize = 1_367;
        let hertz = APART as f32 * SAMPLE_RATE as f32 / LENGTH as f32;
        let tone = Tone {
            hertz,
            sawtooth: 0.5,
            triangle: 0.5,
            ..Tone::default()
        };
        let mut sound = vec![0.0; LENGTH + 100 * BLOCK];
        let mut oscillator = Oscillator::new(0.0, tone);
        for block in sound.chunks_mut(BLOCK) {
            oscillator.render(tone, Rate::CLOCK, block);
        }
        let setting = LadderSetting::new(2_000.0, 1.0, 2.0);
        let blocks = sound.len() / BLOCK;
        let [heard, ..] = filtered([setting; VOICES], |index| sound[index], blocks);
        let power = spectrum(&heard[heard.len() - LENGTH..]);
        // The window of the spectrum widens each harmonic by a few bins.
        let is_harmonic = |bin: usize| (bin + 5) % APART <= 10;
        let (harmonics, others): (Vec<_>, Vec<_>) =
            (5..power.len()).partition(|&bin| is_harmonic(bin));
        let [harmonics, others] =
            [harmonics, others].map(|bins| bins.iter().map(|&bin| power[bin]).sum::<f64>());
        let share = 10.0 * (others / harmonics).log10();
        println!("{share:.0} dB");
        assert!(share < -85.0, "{share} dB");
    }

    #[test]
    fn stays_in_bounds_when_every_setting_jumps() {
        let mut ladder = Ladder::default();
        let mut loudest: f32 = 0.0;
        for (index, block) in noise(2.0, 4.0).enumerate() {
            // The second cutoff is out of range.
            let cutoff = [10.0, 40_000.0, 500.0, 3_000.0, 60.0][index % 5];
            let drive = [0.0, 6.0, 1.0][index % 3];
            let resonance = [0.2, 3.0][index % 2];
            let setting = LadderSetting::new(cutoff, resonance, drive);
            let mut sounds = [(); VOICES].map(|()| block.left.clone());
            let parts = sounds.each_mut().map(|sound| &mut sound[..]);
            ladder.low_pass([setting; VOICES], Rate::CLOCK, parts);
            loudest = loudest.max(peak(&sounds[0]));
        }
        assert!(loudest < 3.0, "{loudest}");
    }
}
