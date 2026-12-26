//! Shapes the balance between low, middle and high.

use serde::{Deserialize, Serialize};

use super::Effect;
use crate::{
    audio::{BLOCK, Rate, StereoBlock},
    dsp::{StateVariable, warped},
    music::Music,
    time::seconds,
};

/// Settings of [`EffectSettings::Equalizer`](super::EffectSettings::Equalizer).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EqualizerSettings {
    /// The bands, each of which hears the one before it. The same low-pass or high-pass twice falls
    /// by 24 instead of 12 dB per octave. Up to four cost little more than one.
    pub bands: &'static [BandSettings],
    /// Decibels for the whole sound, to make up for the loudness that the bands add or take.
    pub trim: f32,
}

/// One band of an equalizer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BandSettings {
    /// What the band does.
    pub shape: BandShape,
    /// Where it does it, in hertz, from 10 to 20000: the center of a bell, the point where a shelf
    /// has half of its decibels, or the cutoff of a pass.
    pub frequency: f32,
    /// From 0.5 to 20. For a bell, how narrow it is. For a pass, the height of the peak at the
    /// cutoff. A pass or a shelf has no bump up to 0.707.
    pub q: f32,
    /// Where it goes while the bass is switched on, if not to the same place.
    pub beside_bass: Option<BesideBass>,
    /// How it moves by itself, if it does.
    pub movement: Option<Movement>,
}

/// What a band does. Gains are in decibels, from -18 to 18.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum BandShape {
    /// Raises or lowers what lies around the frequency.
    Bell(f32),
    /// Raises or lowers what lies below the frequency.
    LowShelf(f32),
    /// Raises or lowers what lies above the frequency.
    HighShelf(f32),
    /// Keeps what lies below the frequency.
    LowPass,
    /// Keeps what lies above the frequency.
    HighPass,
}

/// Another place for a band.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BesideBass {
    /// As in [`BandSettings`].
    pub frequency: f32,
    /// Decibels that the band adds to its gain there. For a pass, that is the gain of what it keeps,
    /// so a high-pass can make up for the loudness that it takes.
    pub gain: f32,
}

/// A slow way without an end that never repeats. It follows from the seed and the time alone.
///
/// Frequency, gain and Q each go from one drawn place to the next, and take different times for it,
/// so that they never turn around together.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Movement {
    /// Picks the way. Bands with the same number move alike.
    pub path: u16,
    /// Seconds from one place to the next for the frequency. The gain takes 1.3 times as long and Q
    /// 1.7 times.
    pub seconds: f32,
    /// How far the frequency moves to either side, in octaves.
    pub octaves: f32,
    /// The same for the gain, in decibels.
    pub gain: f32,
    /// The same for Q, in octaves: 1 lets it get half and twice as high.
    pub q: f32,
}

impl BandSettings {
    /// A band that stays as it is.
    #[must_use]
    pub const fn new(shape: BandShape, frequency: f32, q: f32) -> Self {
        Self {
            shape,
            frequency,
            q,
            beside_bass: None,
            movement: None,
        }
    }

    /// Where the band is at the end of the block that starts now.
    fn place(&self, music: &Music) -> Place {
        let gain = match self.shape {
            BandShape::Bell(gain) | BandShape::LowShelf(gain) | BandShape::HighShelf(gain) => gain,
            BandShape::LowPass | BandShape::HighPass => 0.0,
        };
        let mut place = Place {
            frequency: self.frequency,
            q: self.q,
            gain,
        };
        if let Some(beside) = self.beside_bass {
            place.frequency *= (beside.frequency / self.frequency).powf(music.bass);
            place.gain += beside.gain * music.bass;
        }
        if let Some(movement) = self.movement {
            let end = music.transport.time() + BLOCK as u64;
            let moved = |name, slower: f32| {
                let period = (f64::from(movement.seconds * slower) * seconds(1) as f64) as u64;
                2.0 * music.chance.wander_along(movement.path, name, period, end) - 1.0
            };
            place.frequency *= (movement.octaves * moved("band frequency", 1.0)).exp2();
            place.gain += movement.gain * moved("band gain", 1.3);
            place.q *= (movement.q * moved("band q", 1.7)).exp2();
        }
        place
    }
}

/// Where a band is at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Place {
    frequency: f32,
    q: f32,
    /// In decibels, for a pass that of what it keeps.
    gain: f32,
}

/// The effect.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Equalizer {
    bands: Vec<Band>,
    gain: f64,
    rate: Rate,
}

/// One band that is running.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Band {
    settings: BandSettings,
    /// Where it is at the end of the block heard last.
    place: Place,
    filter: StateVariable,
    /// How much of the input, of what lies around the frequency and of what lies below it add up to
    /// the output.
    mix: [f64; 3],
    /// How far the gains of the filter and the mix move with every sample of this block.
    #[serde(skip)]
    steps: [[f64; 3]; 2],
}

/// A silent filter and the mix that make a curve. The curves are those of the "Audio EQ Cookbook" by
/// Robert Bristow-Johnson.
fn design(shape: BandShape, place: Place, rate: Rate) -> (StateVariable, [f64; 3]) {
    let warped = warped(place.frequency, rate);
    let damping = 1.0 / f64::from(place.q);
    // The amplitude at half the decibels.
    let half = 10.0_f64.powf(f64::from(place.gain) / 40.0);
    let full = half * half;
    let (warped, damping, mix) = match shape {
        BandShape::Bell(_) => {
            // A cut then undoes a boost of the same size.
            let damping = damping / half;
            (warped, damping, [1.0, damping * (full - 1.0), 0.0])
        }
        BandShape::LowShelf(_) => {
            let mix = [1.0, damping * (half - 1.0), full - 1.0];
            (warped / half.sqrt(), damping, mix)
        }
        BandShape::HighShelf(_) => {
            let mix = [full, damping * (1.0 - half) * half, 1.0 - full];
            (warped * half.sqrt(), damping, mix)
        }
        BandShape::LowPass => (warped, damping, [0.0, 0.0, full]),
        BandShape::HighPass => (warped, damping, [full, -damping * full, -full]),
    };
    (StateVariable::from_prototype(warped, damping), mix)
}

impl Band {
    /// A silent band.
    fn new(settings: BandSettings, rate: Rate) -> Self {
        let place = settings.place(&Music::default());
        let (filter, mix) = design(settings.shape, place, rate);
        Self {
            settings,
            place,
            filter,
            mix,
            steps: [[0.0; 3]; 2],
        }
    }

    /// Finds the way through the next block, which has some number of samples. Returns whether the
    /// band moves.
    ///
    /// The numbers behind the curve go there in straight lines. New ones for every block would be
    /// heard as steps.
    fn set_out(&mut self, music: &Music, rate: Rate, samples: usize) -> bool {
        let place = self.settings.place(music);
        if place == self.place {
            self.steps = [[0.0; 3]; 2];
            return false;
        }
        let (mut filter, mix) = design(self.settings.shape, place, rate);
        let step = |to: &[f64; 3], from: &[f64; 3]| {
            std::array::from_fn(|i| (to[i] - from[i]) / samples as f64)
        };
        self.steps = [
            step(filter.gains_mut(), self.filter.gains_mut()),
            step(&mix, &self.mix),
        ];
        self.place = place;
        true
    }

    fn step(&mut self) {
        let numbers = self.filter.gains_mut().iter_mut().chain(&mut self.mix);
        for (number, step) in numbers.zip(self.steps.as_flattened()) {
            *number += step;
        }
    }

    fn next(&mut self, channel: usize, input: f64) -> f64 {
        let [around, below] = self.filter.step(channel, input);
        self.mix[0] * input + self.mix[1] * around + self.mix[2] * below
    }
}

impl Equalizer {
    pub(super) fn new(settings: EqualizerSettings, rate: Rate) -> Self {
        let bands = settings.bands.iter();
        Self {
            bands: bands.map(|&band| Band::new(band, rate)).collect(),
            gain: 10.0_f64.powf(f64::from(settings.trim) / 20.0),
            rate,
        }
    }

    fn run<const MOVES: bool>(&mut self, audio: &mut StereoBlock) {
        for (left, right) in audio.left.iter_mut().zip(&mut audio.right) {
            let mut sample = [*left, *right].map(f64::from);
            for band in &mut self.bands {
                if MOVES {
                    band.step();
                }
                for (channel, sample) in sample.iter_mut().enumerate() {
                    *sample = band.next(channel, *sample);
                }
            }
            [*left, *right] = sample.map(|sample| (sample * self.gain) as f32);
        }
    }
}

impl Effect for Equalizer {
    fn process(&mut self, music: &Music, _sidechain: &StereoBlock, audio: &mut StereoBlock) {
        let samples = audio.left.len();
        let mut moves = false;
        for band in &mut self.bands {
            moves |= band.set_out(music, self.rate, samples);
        }
        // Most bands never move, and then the extra work would be for nothing.
        if moves {
            self.run::<true>(audio);
        } else {
            self.run::<false>(audio);
        }
        for band in &mut self.bands {
            band.filter.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{PI, TAU};

    use super::*;
    use crate::{
        audio::SAMPLE_RATE,
        chance::Chance,
        dsp::FLAT,
        effects::EffectSettings,
        test_sound::{level_at, noise, peak, run, sine},
        time::SampleTime,
    };

    const MOVEMENT: Movement = Movement {
        path: 3,
        seconds: 30.0,
        octaves: 0.5,
        gain: 1.5,
        q: 0.3,
    };

    /// Where a moving band is at the start of every second.
    fn places(seed: u32, movement: Movement, seconds: u32) -> Vec<Place> {
        let band = BandSettings {
            movement: Some(movement),
            ..band(BandShape::Bell(-1.0), 600.0, 1.0)
        };
        let mut music = Music {
            chance: Chance::new(seed),
            ..Music::default()
        };
        let place = |second| {
            music.transport = music.transport.at(SampleTime(super::seconds(second)));
            band.place(&music)
        };
        (0..seconds).map(place).collect()
    }

    #[test]
    fn a_moving_band_wanders_slowly_within_its_limits_and_never_repeats() {
        const HOUR: u32 = 3600;
        let moved = places(1, MOVEMENT, HOUR);
        let frequency = moved.iter().map(|place| (place.frequency / 600.0).log2());
        let gain = moved.iter().map(|place| place.gain + 1.0);
        let q = moved.iter().map(|place| place.q.log2());
        for (way, limit) in [
            (frequency.collect::<Vec<_>>(), 0.5),
            (gain.collect(), 1.5),
            (q.collect(), 0.3),
        ] {
            assert!(peak(&way) <= limit * 1.001, "{}", peak(&way));
            assert!(peak(&way) > limit * 0.9, "{}", peak(&way));
            // From one end to the other it takes at least the 30 s that are set.
            let quickest = way.windows(2).map(|w| (w[1] - w[0]).abs());
            assert!(quickest.fold(0.0, f32::max) < 2.0 * limit * 1.6 / 30.0);
            // No later stretch is like the first two minutes.
            for later in way[120..].windows(120) {
                let apart: Vec<_> = later.iter().zip(&way).map(|(a, b)| a - b).collect();
                assert!(peak(&apart) > 0.2 * limit);
            }
        }
        let others = [
            places(2, MOVEMENT, 120),
            places(
                1,
                Movement {
                    path: 4,
                    ..MOVEMENT
                },
                120,
            ),
        ];
        for other in others {
            let apart = other
                .iter()
                .zip(&moved)
                .map(|(a, b)| (a.gain - b.gain).abs());
            assert!(apart.fold(0.0, f32::max) > 0.5);
        }
    }

    #[test]
    fn a_band_moves_without_steps() {
        // Much faster and further than any that is meant to be heard.
        let movement = Movement {
            seconds: 0.5,
            octaves: 1.0,
            gain: 6.0,
            q: 1.0,
            ..MOVEMENT
        };
        for shape in [
            BandShape::Bell(0.0),
            BandShape::LowShelf(0.0),
            BandShape::HighShelf(0.0),
            BandShape::HighPass,
            BandShape::LowPass,
        ] {
            let band = BandSettings {
                movement: Some(movement),
                ..band(shape, 300.0, 1.0)
            };
            let mut equalizer = Equalizer::new(
                EqualizerSettings {
                    bands: vec![band].leak(),
                    trim: 0.0,
                },
                Rate::CLOCK,
            );
            let mut music = Music::default();
            let mut heard = Vec::new();
            for mut block in sine(300.0, 4.0) {
                equalizer.process(&music, &block.clone(), &mut block);
                music.transport = music.transport.after_block();
                heard.extend(block.left);
            }
            let tone = level_at(&heard, 300.0);
            // A step or a corner where blocks meet repeats 375 times per second.
            for other in [675.0, 1_050.0, 1_425.0] {
                let step = level_at(&heard, other) - tone;
                assert!(step < -75.0, "{shape:?}: {step} dB at {other} Hz");
            }
        }
    }

    #[test]
    fn a_band_has_another_place_beside_the_bass() {
        let settings = BandSettings {
            beside_bass: Some(BesideBass {
                frequency: 160.0,
                gain: 1.0,
            }),
            ..band(BandShape::HighPass, 40.0, FLAT)
        };
        let settings = EqualizerSettings {
            bands: vec![settings].leak(),
            trim: 0.0,
        };
        for (bass, frequency, gain) in [(0.0, 40.0, 0.0), (0.5, 80.0, 0.5), (1.0, 160.0, 1.0)] {
            let music = Music {
                bass,
                ..Music::default()
            };
            let mut equalizer = Equalizer::new(settings, Rate::CLOCK);
            let heard = sine(100.0, 1.0).flat_map(|mut block| {
                equalizer.process(&music, &block.clone(), &mut block);
                block.left
            });
            let heard: Vec<_> = heard.collect();
            let level = level_at(&heard[24_000..], 100.0);
            let expected = ideal(band(BandShape::HighPass, frequency, FLAT), 100.0);
            assert!((level - expected - gain).abs() < 0.01, "{bass}: {level}");
        }
    }

    const fn band(shape: BandShape, frequency: f32, q: f32) -> BandSettings {
        BandSettings::new(shape, frequency, q)
    }

    /// The gain in decibels that the cookbook's analog filter has at a frequency, after the warping
    /// that a digital filter brings with it.
    fn ideal(band: BandSettings, hertz: f64) -> f64 {
        let warp = |hertz: f64| (PI * hertz / f64::from(SAMPLE_RATE)).tan();
        let x = warp(hertz) / warp(band.frequency.into());
        let q = f64::from(band.q);
        let a = |decibels: f32| 10.0_f64.powf(f64::from(decibels) / 40.0);
        // Factors of s squared, s and 1, above and below the line.
        let (scale, above, below) = match band.shape {
            BandShape::Bell(gain) => {
                let a = a(gain);
                (1.0, [1.0, a / q, 1.0], [1.0, 1.0 / (a * q), 1.0])
            }
            BandShape::LowShelf(gain) => {
                let a = a(gain);
                (a, [1.0, a.sqrt() / q, a], [a, a.sqrt() / q, 1.0])
            }
            BandShape::HighShelf(gain) => {
                let a = a(gain);
                (a, [a, a.sqrt() / q, 1.0], [1.0, a.sqrt() / q, a])
            }
            BandShape::LowPass => (1.0, [0.0, 0.0, 1.0], [1.0, 1.0 / q, 1.0]),
            BandShape::HighPass => (1.0, [1.0, 0.0, 0.0], [1.0, 1.0 / q, 1.0]),
        };
        let size =
            |[square, linear, constant]: [f64; 3]| (constant - square * x * x).hypot(linear * x);
        20.0 * (scale * size(above) / size(below)).log10()
    }

    #[test]
    fn follows_the_curves_of_the_cookbook() {
        const CURVES: [&[BandSettings]; 7] = [
            &[band(BandShape::Bell(-3.0), 700.0, 0.7)],
            &[band(BandShape::Bell(12.0), 8_000.0, 4.0)],
            &[band(BandShape::LowShelf(6.0), 200.0, FLAT)],
            &[band(BandShape::HighShelf(-6.0), 3_000.0, 1.0)],
            &[band(BandShape::LowPass, 4_500.0, 0.6)],
            &[band(BandShape::HighPass, 120.0, FLAT); 2],
            &[
                band(BandShape::HighPass, 60.0, 2.0),
                band(BandShape::LowShelf(-4.0), 300.0, FLAT),
                band(BandShape::Bell(5.0), 1_000.0, 1.0),
                band(BandShape::HighShelf(3.0), 6_000.0, FLAT),
            ],
        ];
        for bands in CURVES {
            let trim = 1.5;
            let settings = EffectSettings::Equalizer(EqualizerSettings { bands, trim });
            // A single click holds every frequency at the same level.
            let click = sine(0.0, 0.5).enumerate().map(|(index, mut block)| {
                block.left[0] = if index == 0 { 1.0 } else { 0.0 };
                block
            });
            let heard = run(settings, click);
            assert!(heard.right.iter().all(|&sample| sample == 0.0));
            for step in 0..=30 {
                let hertz = 20.0 * 1_000.0_f64.powf(f64::from(step) / 30.0);
                let turn = TAU * hertz / f64::from(SAMPLE_RATE);
                let sum = heard
                    .left
                    .iter()
                    .enumerate()
                    .fold([0.0; 2], |sum, (i, &s)| {
                        let (sin, cos) = (turn * i as f64).sin_cos();
                        [sum[0] + f64::from(s) * cos, sum[1] + f64::from(s) * sin]
                    });
                let level = 20.0 * sum[0].hypot(sum[1]).log10();
                let expected = bands.iter().map(|&band| ideal(band, hertz)).sum::<f64>();
                let expected = expected + f64::from(trim);
                assert!(
                    expected < -60.0 || (level - expected).abs() < 1e-3,
                    "{level} instead of {expected} dB at {hertz} Hz, {bands:?}"
                );
            }
        }
    }

    #[test]
    fn stays_bounded_at_extreme_settings_and_falls_silent() {
        let shapes = [18.0, -18.0].into_iter().flat_map(|gain| {
            [
                (BandShape::Bell(gain), gain),
                (BandShape::LowShelf(gain), gain),
                (BandShape::HighShelf(gain), gain),
            ]
        });
        for (shape, gain) in shapes.chain([(BandShape::LowPass, 0.0), (BandShape::HighPass, 0.0)]) {
            for (frequency, q) in [(10.0, 0.5), (10.0, 20.0), (20_000.0, 0.5), (20_000.0, 20.0)] {
                let settings = EffectSettings::Equalizer(EqualizerSettings {
                    bands: vec![band(shape, frequency, q)].leak(),
                    trim: 0.0,
                });
                let mut equalizer = settings.build(Rate::CLOCK);
                let peaks = noise(1.0, 2.0).chain(sine(0.0, 80.0)).map(|mut block| {
                    let sound = block.clone();
                    equalizer
                        .get_mut()
                        .process(&Music::default(), &sound, &mut block);
                    peak(&[&*block.left, &*block.right].concat())
                });
                let peaks: Vec<_> = peaks.collect();
                let highest = 10.0_f32.powf(gain.max(0.0) / 20.0) * q.max(1.0);
                let loudest = peaks.iter().copied().fold(0.0, f32::max);
                assert!(loudest < 3.0 * highest, "{loudest}, {settings:?}");
                assert_eq!(peaks.last(), Some(&0.0), "{settings:?}");
            }
        }
    }
}
