//! Shapes the balance between low, middle and high.

use serde::{Deserialize, Serialize};

use super::{Effect, amplitude, compressor::kept};
use crate::{
    audio::{BLOCK, Gain, Rate, StereoBlock, flush},
    dsp::{Pair, StateVariable, TwoSamples, both, ease, warped},
    music::Music,
    time::seconds,
};

/// Settings of [`EffectSettings::Equalizer`](super::EffectSettings::Equalizer).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EqualizerSettings {
    /// The bands, each of which hears the one before it. The same low-pass or high-pass twice falls
    /// by 24 instead of 12 dB per octave. Four cost about three times as much as one.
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
    /// How it makes room for what the equalizer listens to, if it does.
    pub yields: Option<Yielding>,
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

/// Takes from the gain of a band while there is sound in the same band of what the equalizer
/// [listens to](super::SlotSettings::listens_to).
///
/// A bell hears what lies around its frequency, a shelf or a pass what lies on the side that it
/// changes or keeps. It hears that at its [`BandSettings::frequency`], wherever the band itself has
/// moved. Levels are the mean square of both channels in decibels, so a full-scale sine has -3.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Yielding {
    /// The level at which the band begins to yield.
    pub from: f32,
    /// The level at which it yields as far as it can, above `from`.
    pub to: f32,
    /// How many decibels it yields then.
    pub most: f32,
    /// Seconds until 63% of the way is done.
    pub attack: f32,
    /// Seconds until 63% of it is undone, not counting the attack. It has to be long enough to
    /// bridge the gaps between notes, or the sound pulses with them.
    pub release: f32,
}

impl Yielding {
    /// The decibels to yield to a steady sound of this level.
    fn wanted(&self, level: f32) -> f32 {
        self.most * ease(((level - self.from) / (self.to - self.from)).clamp(0.0, 1.0))
    }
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
            yields: None,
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
    /// Decibels for the whole sound.
    trim: f32,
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
    ear: Option<Ear>,
    /// The filter and the mix at the end of this block, if they are others.
    #[serde(skip)]
    goal: Option<(StateVariable, [f64; 3])>,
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

/// Below this many decibels, nobody hears that something yields.
const UNHEARD: f32 = 0.004;

/// Hears one band of another sound and decides how far to yield to it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ear {
    yielding: Yielding,
    filter: StateVariable,
    mix: [f64; 3],
    /// What the level asks for, in decibels. It rises at once and falls with the release.
    held: f32,
    /// What is yielded, which follows with the attack.
    yielded: f32,
}

impl Ear {
    /// One that has heard only silence, for a band that yields in this way.
    #[must_use]
    pub fn new(yielding: Yielding, band: &BandSettings, rate: Rate) -> Self {
        let place = Place {
            frequency: band.frequency,
            q: band.q,
            gain: 0.0,
        };
        let shape = match band.shape {
            BandShape::Bell(_) => BandShape::Bell(0.0),
            BandShape::LowShelf(_) | BandShape::LowPass => BandShape::LowPass,
            BandShape::HighShelf(_) | BandShape::HighPass => BandShape::HighPass,
        };
        let (filter, mix) = design(shape, place, rate);
        let mix = match shape {
            // A bell without a gain leaves everything as it is. What it would change lies around it.
            BandShape::Bell(_) => [0.0, 1.0 / f64::from(band.q), 0.0],
            _ => mix,
        };
        Self {
            yielding,
            filter,
            mix,
            held: 0.0,
            yielded: 0.0,
        }
    }

    /// Hears one block, or as many samples as last that long, and returns the decibels to yield at its
    /// end. Both sides have the same length.
    pub fn follow(&mut self, left: &[f32], right: &[f32]) -> f32 {
        let samples = left.len();
        let two = TwoSamples::new(&self.filter, &self.mix);
        let mut state = self.filter.state();
        let mut power = Pair::splat(0.0);
        let (left, odd_left) = left.as_chunks();
        let (right, odd_right) = right.as_chunks();
        for (&left, &right) in left.iter().zip(right) {
            let [first, second] = two.step(&mut state, pairs(left, right));
            power = power + (first * first + second * second);
        }
        self.filter.set_state(state);
        let mut power: f64 = power.lanes().iter().sum();
        for (&left, &right) in odd_left.iter().zip(odd_right) {
            let heard = next(&mut self.filter, &self.mix, [left, right].map(f64::from));
            power += heard[0] * heard[0] + heard[1] * heard[1];
        }
        self.filter.flush();
        let power = power / (2 * samples) as f64;
        // Silence has a level too.
        let wanted = self.yielding.wanted(10.0 * (power as f32 + 1e-12).log10());
        let released = wanted + (self.held - wanted) * kept(self.yielding.release);
        self.held = flush(released.max(wanted));
        let distance = self.yielded - self.held;
        self.yielded = flush(self.held + distance * kept(self.yielding.attack));
        self.yielded
    }

    /// Whether nothing yields, nor will while there is silence.
    #[must_use]
    pub fn rests(&self) -> bool {
        self.held.max(self.yielded) < UNHEARD
    }
}

/// The next sample of both channels, from a filter and the shares of the input, of what lies around
/// the frequency and of what lies below it.
#[inline]
fn next(filter: &mut StateVariable, mix: &[f64; 3], input: [f64; 2]) -> [f64; 2] {
    let [around, below] = filter.step(input);
    both(|c| mix[0] * input[c] + mix[1] * around[c] + mix[2] * below[c])
}

/// Two samples, each with both channels side by side.
#[inline]
fn pairs(left: [f32; 2], right: [f32; 2]) -> [Pair; 2] {
    [0, 1].map(|i| Pair::from([left[i], right[i]].map(f64::from)))
}

/// Sends sound through some bands, one after the other. The number of bands is fixed, so that the
/// compiler can keep what they hold in registers.
fn run<const COUNT: usize, const MOVES: bool>(bands: &mut [Band; COUNT], audio: &mut StereoBlock) {
    let samples = audio.left.len();
    let mut ways = bands.each_ref().map(|band| band.way(samples));
    let mut states = bands.each_ref().map(|band| band.filter.state());
    let (left, odd_left) = audio.left.as_chunks_mut();
    let (right, odd_right) = audio.right.as_chunks_mut();
    for (left, right) in left.iter_mut().zip(right) {
        let mut sound = pairs(*left, *right);
        for ([band, step], state) in ways.iter_mut().zip(&mut states) {
            if MOVES {
                band.advance(step);
            }
            sound = band.step(state, sound);
        }
        let [first, second] = sound.map(|sample| sample.lanes().map(|sample| sample as f32));
        (*left, *right) = ([first[0], second[0]], [first[1], second[1]]);
    }
    for (band, state) in bands.iter_mut().zip(states) {
        band.filter.set_state(state);
        band.arrive();
    }
    // At some rates a block has an odd number of samples. The last one is at the end of the way.
    for (left, right) in odd_left.iter_mut().zip(odd_right) {
        let sample = [*left, *right].map(f64::from);
        let sample = bands.iter_mut().fold(sample, |sample, band| {
            next(&mut band.filter, &band.mix, sample)
        });
        [*left, *right] = sample.map(|sample| sample as f32);
    }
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
            ear: settings
                .yields
                .map(|yielding| Ear::new(yielding, &settings, rate)),
            goal: None,
        }
    }

    /// Sets the goal for the next block, in which the equalizer hears this sound.
    fn set_out(&mut self, music: &Music, sidechain: &StereoBlock, rate: Rate) {
        let mut place = self.settings.place(music);
        if let Some(ear) = &mut self.ear {
            place.gain -= ear.follow(&sidechain.left, &sidechain.right);
        }
        if place != self.place {
            self.goal = Some(design(self.settings.shape, place, rate));
            self.place = place;
        }
    }

    /// The numbers behind the curve at the start of the block, and how far they move with every two
    /// samples.
    ///
    /// They go to their goal in straight lines. New ones for every block would be heard as steps.
    fn way(&self, samples: usize) -> [TwoSamples; 2] {
        let start = TwoSamples::new(&self.filter, &self.mix);
        let goal = match &self.goal {
            Some((filter, mix)) => TwoSamples::new(filter, mix),
            None => start,
        };
        start.way(&goal, samples)
    }

    /// Stays at the goal.
    fn arrive(&mut self) {
        if let Some((filter, mix)) = self.goal.take() {
            self.filter.set(&filter);
            self.mix = mix;
        }
    }
}

impl Equalizer {
    pub(super) fn new(settings: EqualizerSettings, rate: Rate) -> Self {
        let bands = settings.bands.iter();
        Self {
            bands: bands.map(|&band| Band::new(band, rate)).collect(),
            trim: settings.trim,
            rate,
        }
    }

    /// Sends sound through all bands, up to four of them at once.
    fn run<const MOVES: bool>(&mut self, audio: &mut StereoBlock) {
        let (four, rest) = self.bands.as_chunks_mut::<4>();
        let (three, rest) = rest.as_chunks_mut::<3>();
        let (two, rest) = rest.as_chunks_mut::<2>();
        let (one, _) = rest.as_chunks_mut::<1>();
        for bands in four {
            run::<_, MOVES>(bands, audio);
        }
        for bands in three {
            run::<_, MOVES>(bands, audio);
        }
        for bands in two {
            run::<_, MOVES>(bands, audio);
        }
        for bands in one {
            run::<_, MOVES>(bands, audio);
        }
    }
}

impl Effect for Equalizer {
    fn process(&mut self, music: &Music, sidechain: Option<&StereoBlock>, audio: &mut StereoBlock) {
        let heard = sidechain.unwrap_or(audio);
        for band in &mut self.bands {
            band.set_out(music, heard, self.rate);
        }
        // Elements are often silent.
        if audio.is_silent() && self.bands.iter().all(|band| band.filter.is_silent()) {
            self.bands.iter_mut().for_each(Band::arrive);
            return;
        }
        // Most equalizers never move, and then the extra work would be for nothing.
        if self.bands.iter().any(|band| band.goal.is_some()) {
            self.run::<true>(audio);
        } else {
            self.run::<false>(audio);
        }
        for band in &mut self.bands {
            band.filter.flush();
        }
        if self.trim != 0.0 {
            audio.scale(Gain::constant(amplitude(self.trim)));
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
        test_sound::{Recording, level_at, noise, peak, run, scaled, sine},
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

    /// A sound in blocks as long as they are at some rate.
    fn cut(sound: &Recording, rate: Rate) -> Vec<StereoBlock> {
        let mut time = SampleTime(0);
        let (mut left, mut right) = (&sound.left[..], &sound.right[..]);
        let mut blocks = Vec::new();
        while left.len() >= rate.block(time) {
            let mut block = StereoBlock::SILENCE;
            block.silence(rate.block(time));
            for (rest, side) in [(&mut left, &mut block.left), (&mut right, &mut block.right)] {
                let (now, later) = rest.split_at(side.len());
                side.copy_from_slice(now);
                *rest = later;
            }
            blocks.push(block);
            time.0 += BLOCK as u64;
        }
        blocks
    }

    #[test]
    fn the_length_of_blocks_makes_no_difference() {
        const BANDS: &[BandSettings] = &[
            band(BandShape::HighPass, 60.0, FLAT),
            band(BandShape::Bell(5.0), 1_000.0, 1.0),
            band(BandShape::LowPass, 6_000.0, FLAT),
        ];
        let rate = Rate::new(44_100).expect("in the range");
        let settings = EqualizerSettings {
            bands: BANDS,
            trim: 0.0,
        };
        let sound = Recording::of(noise(0.5, 0.5));
        let [whole, odd] = [Rate::CLOCK, rate].map(|cuts| {
            let mut equalizer = Equalizer::new(settings, rate);
            let blocks = cut(&sound, cuts).into_iter().map(|mut block| {
                equalizer.process(&Music::default(), None, &mut block);
                block
            });
            Recording::of(blocks)
        });
        let apart = |a: &[f32], b: &[f32]| {
            let apart: Vec<_> = a.iter().zip(b).map(|(a, b)| a - b).collect();
            peak(&apart)
        };
        assert!(apart(&whole.left, &odd.left) < 1e-6);
        assert!(apart(&whole.right, &odd.right) < 1e-6);
    }

    #[test]
    fn bands_move_on_their_own_also_among_others() {
        let moving = |shape, path| BandSettings {
            movement: Some(Movement {
                path,
                seconds: 0.5,
                ..MOVEMENT
            }),
            ..band(shape, 500.0, 1.0)
        };
        let still = band(BandShape::Bell(4.0), 2_000.0, 1.0);
        let bands = [
            moving(BandShape::Bell(2.0), 1),
            still,
            moving(BandShape::HighPass, 2),
            moving(BandShape::HighShelf(-3.0), 3),
        ];
        let heard = |groups: &[&[BandSettings]]| {
            let mut equalizers: Vec<_> = groups
                .iter()
                .map(|bands| EqualizerSettings {
                    bands: bands.to_vec().leak(),
                    trim: 0.0,
                })
                .map(|settings| Equalizer::new(settings, Rate::CLOCK))
                .collect();
            let mut music = Music::default();
            let blocks = noise(0.5, 1.0).map(|mut block| {
                for equalizer in &mut equalizers {
                    equalizer.process(&music, None, &mut block);
                }
                music.transport = music.transport.after_block();
                block
            });
            Recording::of(blocks)
        };
        let together = heard(&[&bands]);
        for groups in [
            &[&bands[..1], &bands[1..]][..],
            &[&bands[..2], &bands[2..3], &bands[3..]],
        ] {
            let apart = heard(groups);
            let apart = apart.left.iter().zip(&together.left).map(|(a, b)| a - b);
            let apart = peak(&apart.collect::<Vec<_>>());
            assert!(apart < 1e-6, "{apart}");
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
        // At the second one, some blocks have an odd number of samples.
        let rates = [Rate::CLOCK, Rate::new(44_100).expect("in the range")];
        let shapes = [
            BandShape::Bell(0.0),
            BandShape::LowShelf(0.0),
            BandShape::HighShelf(0.0),
            BandShape::HighPass,
            BandShape::LowPass,
        ];
        for (shape, rate) in shapes
            .into_iter()
            .flat_map(|shape| rates.map(|rate| (shape, rate)))
        {
            let band = BandSettings {
                movement: Some(movement),
                ..band(shape, 300.0, 1.0)
            };
            let mut equalizer = Equalizer::new(
                EqualizerSettings {
                    bands: vec![band].leak(),
                    trim: 0.0,
                },
                rate,
            );
            let mut music = Music::default();
            let mut heard = Vec::new();
            for mut block in cut(&Recording::of(sine(300.0, 4.0)), rate) {
                equalizer.process(&music, None, &mut block);
                music.transport = music.transport.after_block();
                heard.extend(block.left);
            }
            let tone = level_at(&heard, 300.0);
            // A step or a corner where blocks meet repeats 375 times per second. The sound itself is
            // made for the clock, so at another rate that is where it seems to be.
            for other in [1.0, 2.0, 3.0].map(|times| 300.0 + times * 375.0 / rate.per_tick()) {
                let step = level_at(&heard, other) - tone;
                assert!(
                    step < -75.0,
                    "{shape:?} at {rate:?}: {step} dB at {other} Hz"
                );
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
                equalizer.process(&music, None, &mut block);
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
        const CURVES: [&[BandSettings]; 8] = [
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
            &[
                band(BandShape::HighPass, 30.0, FLAT),
                band(BandShape::Bell(2.0), 100.0, 1.0),
                band(BandShape::Bell(-3.0), 300.0, 1.0),
                band(BandShape::Bell(4.0), 900.0, 1.0),
                band(BandShape::Bell(-2.0), 2_500.0, 1.0),
                band(BandShape::HighShelf(3.0), 6_000.0, FLAT),
                band(BandShape::LowPass, 12_000.0, FLAT),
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
                    equalizer
                        .get_mut()
                        .process(&Music::default(), None, &mut block);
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

    const YIELDING: Yielding = Yielding {
        from: -40.0,
        to: -20.0,
        most: 3.0,
        attack: 0.1,
        release: 1.0,
    };

    /// The decibels that a band yields after every block of a sound that it listens to.
    fn yielded(
        settings: BandSettings,
        rate: Rate,
        sound: impl Iterator<Item = StereoBlock>,
    ) -> Vec<f32> {
        let yielding = settings.yields.expect("it yields");
        let mut ear = Ear::new(yielding, &settings, rate);
        sound
            .map(|block| ear.follow(&block.left, &block.right))
            .collect()
    }

    fn last(values: &[f32]) -> f32 {
        *values.last().expect("there are some")
    }

    #[test]
    fn a_band_keeps_up_with_its_way_through_silence() {
        let settings = BandSettings {
            yields: Some(YIELDING),
            ..band(BandShape::Bell(0.0), 700.0, 1.0)
        };
        let settings = EqualizerSettings {
            bands: vec![settings].leak(),
            trim: 0.0,
        };
        let mut equalizer = Equalizer::new(settings, Rate::CLOCK);
        for lead in sine(700.0, 4.0) {
            equalizer.process(
                &Music::default(),
                Some(&lead),
                &mut StereoBlock::SILENCE.clone(),
            );
        }
        let heard = sine(700.0, 1.0).flat_map(|mut block| {
            equalizer.process(&Music::default(), None, &mut block);
            block.left
        });
        let level = level_at(&heard.collect::<Vec<_>>(), 700.0);
        assert!((level + 3.0).abs() < 0.1, "{level}");
    }

    #[test]
    fn a_band_that_moved_in_silence_stays_there_also_in_a_copy() {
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
        let mut equalizer = Equalizer::new(settings, Rate::CLOCK);
        let music = Music {
            bass: 1.0,
            ..Music::default()
        };
        let silence = StereoBlock::SILENCE;
        equalizer.process(&music, Some(&silence), &mut silence.clone());
        let bytes = postcard::to_allocvec(&equalizer).expect("it can be written");
        let mut copy: Equalizer = postcard::from_bytes(&bytes).expect("it can be read");
        for sound in noise(0.5, 0.1) {
            let [one, other] = [&mut equalizer, &mut copy].map(|equalizer| {
                let mut heard = sound.clone();
                equalizer.process(&music, Some(&sound), &mut heard);
                heard
            });
            assert_eq!(one, other);
        }
    }

    #[test]
    fn a_band_yields_only_to_sound_in_the_same_band() {
        // A sine whose mean square is -20 dB, where the band yields as far as it can.
        let tone = |hertz| scaled(sine(hertz, 4.0), 0.1 * std::f32::consts::SQRT_2);
        for (shape, inside, outside) in [
            (BandShape::Bell(0.0), 700.0, [50.0, 9_000.0]),
            (BandShape::LowShelf(0.0), 80.0, [7_000.0; 2]),
            (BandShape::HighShelf(0.0), 6_000.0, [70.0; 2]),
        ] {
            let band = BandSettings {
                yields: Some(YIELDING),
                ..band(shape, 700.0, 1.0)
            };
            let heard = yielded(band, Rate::CLOCK, tone(inside));
            assert!(
                (last(&heard) - 3.0).abs() < 0.01,
                "{shape:?}: {}",
                last(&heard)
            );
            for hertz in outside {
                let heard = yielded(band, Rate::CLOCK, tone(hertz));
                assert!(
                    last(&heard) < 0.05,
                    "{shape:?} at {hertz}: {}",
                    last(&heard)
                );
            }
        }
        // A quieter sound gets less room, and one below the range none.
        let band = BandSettings {
            yields: Some(YIELDING),
            ..band(BandShape::Bell(0.0), 700.0, 1.0)
        };
        for (level, expected) in [(-10.0, 1.5), (-21.0, 0.0)] {
            let quiet = scaled(tone(700.0), 10.0_f32.powf(level / 20.0));
            let heard = last(&yielded(band, Rate::CLOCK, quiet));
            assert!((heard - expected).abs() < 0.1, "{level}: {heard}");
        }
    }

    #[test]
    fn a_band_hears_the_last_sample_of_a_block_with_an_odd_number() {
        let rate = Rate::new(44_100).expect("in the range");
        let mut click = StereoBlock::SILENCE;
        click.silence(117);
        click.left[116] = 1.0;
        let band = BandSettings {
            yields: Some(YIELDING),
            ..band(BandShape::HighShelf(0.0), 700.0, 1.0)
        };
        assert!(last(&yielded(band, rate, std::iter::once(click))) > 0.0);
    }

    #[test]
    fn what_a_band_yields_is_missing_from_the_sound_in_that_band() {
        let band = BandSettings {
            yields: Some(YIELDING),
            ..band(BandShape::Bell(0.0), 700.0, 1.0)
        };
        let settings = EqualizerSettings {
            bands: vec![band].leak(),
            trim: 0.0,
        };
        for (hertz, expected) in [(700.0, -3.0), (5_000.0, 0.0)] {
            let mut equalizer = Equalizer::new(settings, Rate::CLOCK);
            let heard = sine(hertz, 4.0).zip(sine(700.0, 4.0));
            let heard = heard.flat_map(|(mut block, lead)| {
                equalizer.process(&Music::default(), Some(&lead), &mut block);
                block.left
            });
            let heard: Vec<_> = heard.collect();
            let level = level_at(&heard[144_000..], hertz);
            assert!((level - expected).abs() < 0.1, "{hertz} Hz: {level}");
        }
    }

    #[test]
    fn a_band_does_not_pulse_with_quick_notes() {
        let band = BandSettings {
            yields: Some(YIELDING),
            ..band(BandShape::Bell(0.0), 700.0, 1.0)
        };
        for rate in [4.0, 8.0, 16.0] {
            // Notes that start at once and are gone before the next one.
            let mut time = 0.0;
            let notes = sine(700.0, 8.0).map(|mut block| {
                for (left, right) in block.left.iter_mut().zip(&mut block.right) {
                    let level = 0.15 * (-6.0 * (time * rate % 1.0) as f32).exp();
                    (*left, *right) = (*left * level, *right * level);
                    time += 1.0 / f64::from(SAMPLE_RATE);
                }
                block
            });
            let heard = yielded(band, Rate::CLOCK, notes);
            let steady = &heard[heard.len() / 2..];
            let [low, high] = [f32::min, f32::max]
                .map(|choose| steady.iter().copied().reduce(choose).expect("some"));
            assert!(low > 1.5, "{rate} per second: {low}");
            assert!(high - low < 0.25, "{rate} per second: {low} to {high}");
        }
    }

    #[test]
    fn attack_and_release_of_a_band_take_the_time_that_is_set() {
        let band = BandSettings {
            yields: Some(YIELDING),
            ..band(BandShape::Bell(0.0), 700.0, 1.0)
        };
        let sound = sine(700.0, 2.0).chain(sine(0.0, 6.0));
        let heard = yielded(band, Rate::CLOCK, sound);
        let second = SAMPLE_RATE as usize / BLOCK;
        let (rise, fall) = heard.split_at(2 * second);
        let time = |blocks: Option<usize>| blocks.expect("it is met") as f32 / second as f32;
        let attack = time(rise.iter().position(|&yielded| yielded > 3.0 * 0.632));
        let release = time(fall.iter().position(|&yielded| yielded < 3.0 * 0.368));
        assert!((attack - 0.1).abs() < 0.02, "{attack}");
        assert!((release - 1.1).abs() < 0.05, "{release}");
        assert!(last(&heard) < 0.02);
    }

    #[test]
    fn nothing_is_left_of_what_was_yielded_after_a_long_silence() {
        let settings = BandSettings {
            yields: Some(YIELDING),
            ..band(BandShape::Bell(0.0), 700.0, 1.0)
        };
        let mut ear = Ear::new(YIELDING, &settings, Rate::CLOCK);
        for block in sine(700.0, 1.0).chain(sine(0.0, 60.0)) {
            ear.follow(&block.left, &block.right);
            assert!(!ear.held.is_subnormal() && !ear.yielded.is_subnormal());
        }
        assert_eq!([ear.held, ear.yielded], [0.0; 2]);
    }
}
