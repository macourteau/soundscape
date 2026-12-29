//! Effects change the sound of a track, an element, a shared bus or the master.
//!
//! To add one: write its module with a type that implements [`Effect`], then add it to
//! [`EffectSettings`] and [`AnyEffect`]. The compiler points at every place that needs it.

mod at_clock;
mod compressor;
mod echo;
mod equalizer;
mod limiter;
mod long_echo;
mod mono_bass;
mod reverb;
mod saturation;

use serde::{Deserialize, Serialize};

use crate::{
    audio::{Gain, Rate, StereoBlock},
    dsp::StereoDelay,
    mixer::BusId,
    music::Music,
};
pub use at_clock::AtClock;
pub(crate) use compressor::mean_square;
pub use compressor::{Compressor, CompressorSettings, Lasting};
pub use echo::{Echo, EchoSettings, NoteValue};
pub use equalizer::{
    BandSettings, BandShape, BesideBass, Ear, Equalizer, EqualizerSettings, Movement, Yielding,
};
pub use limiter::{Limiter, LimiterSettings};
pub use long_echo::{LongEcho, LongEchoSettings};
pub use mono_bass::MonoBass;
pub use reverb::{Reverb, ReverbSettings};
pub use saturation::{Saturation, SaturationSettings};

/// A sound effect that is running.
///
/// All of its state can be serialized, except caches that can be computed again, so that a copy goes
/// on exactly. It must not allocate memory after it is created.
pub trait Effect {
    /// Replaces one block of sound with the effect's version of it, without any of the original:
    /// an echo returns only its repeats. Where the original is wanted, [`SlotSettings::mix`] adds it.
    ///
    /// `sidechain` is what the effect listens to when it decides what to do: the sound of
    /// [other buses](SlotSettings::listens_to) at the same moment, to the sample. Without one, it
    /// listens to the sound that it changes. Most effects have no use for it.
    fn process(&mut self, music: &Music, sidechain: Option<&StereoBlock>, audio: &mut StereoBlock);
}

/// Names an effect and says how it is set. The same effect can be set differently in each slot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EffectSettings {
    /// Evens out loud and quiet notes, or makes room for other sounds.
    Compressor(CompressorSettings),
    /// Dark repeats in time with the beat.
    Echo(EchoSettings),
    /// Bells, shelves, low-passes and high-passes, one after the other.
    Equalizer(EqualizerSettings),
    /// The last gain, with a safety net against overload, for the master.
    Limiter(LimiterSettings),
    /// Repeats of a whole phrase, bars later.
    LongEcho(LongEchoSettings),
    /// Makes both channels the same below about 120 Hz.
    MonoBass,
    /// A dark, dense, long reverb, for a shared bus.
    Reverb(ReverbSettings),
    /// Gentle rounding of peaks.
    Saturation(SaturationSettings),
    /// Takes away exactly what it listens to.
    #[cfg(test)]
    Without,
}

impl EffectSettings {
    /// Creates the effect, silent. Those that [need the clock](Self::needs_clock) ignore the rate.
    #[must_use]
    pub fn build(self, rate: Rate) -> AnyEffect {
        match self {
            Self::Compressor(settings) => AnyEffect::Compressor(Compressor::new(settings)),
            Self::Echo(settings) => AnyEffect::Echo(Echo::new(settings)),
            Self::Equalizer(settings) => AnyEffect::Equalizer(Equalizer::new(settings, rate)),
            Self::Limiter(settings) => AnyEffect::Limiter(Limiter::new(settings, rate)),
            Self::LongEcho(settings) => AnyEffect::LongEcho(LongEcho::new(settings)),
            Self::MonoBass => AnyEffect::MonoBass(MonoBass::new(rate)),
            Self::Reverb(settings) => AnyEffect::Reverb(Reverb::new(settings)),
            Self::Saturation(settings) => AnyEffect::Saturation(Saturation::new(settings)),
            #[cfg(test)]
            Self::Without => AnyEffect::Without(tests::Without),
        }
    }
}

impl EffectSettings {
    /// Whether the effect only runs at the rate of the clock. That is for dark ones that hold much
    /// memory: they sound the same at every rate and need no more of it.
    const fn needs_clock(self) -> bool {
        matches!(self, Self::Echo(_) | Self::LongEcho(_) | Self::Reverb(_))
    }

    /// Ticks by which the effect holds back all of its sound, because it has to look ahead. The
    /// mixer delays everything else by as much. A delay that is part of the sound does not count.
    #[must_use]
    pub const fn latency(self) -> usize {
        match self {
            Self::Limiter(_) => limiter::LATENCY,
            Self::Compressor(_)
            | Self::Echo(_)
            | Self::Equalizer(_)
            | Self::LongEcho(_)
            | Self::MonoBass
            | Self::Reverb(_)
            | Self::Saturation(_) => 0,
            #[cfg(test)]
            Self::Without => 0,
        }
    }
}

/// The factor by which a gain in decibels multiplies every sample.
fn amplitude(decibels: f32) -> f32 {
    10.0_f32.powf(decibels / 20.0)
}

/// Whether a whole chain runs at the rate of the clock, because one of its effects has to. Its
/// filters then need no other form for each rate either.
fn runs_at_clock(chain: &[SlotSettings], rate: Rate) -> bool {
    !rate.is_clock() && chain.iter().any(|slot| slot.effect.needs_clock())
}

/// The latency of a whole chain, in samples.
pub(crate) fn total_latency(chain: &[SlotSettings], rate: Rate) -> usize {
    let latencies = chain.iter().map(|slot| rate.samples(slot.effect.latency()));
    let converters = if runs_at_clock(chain, rate) {
        AtClock::latency(rate)
    } else {
        0
    };
    latencies.sum::<usize>() + converters
}

/// How late the sound is in front of a slot, in samples. In a chain at the rate of the clock, that is
/// not a whole number of them, so the chain itself makes up for it.
pub(crate) fn latency_before(chain: &[SlotSettings], slot: usize, rate: Rate) -> usize {
    if runs_at_clock(chain, rate) {
        0
    } else {
        total_latency(&chain[..slot], rate)
    }
}

/// Any effect, in a form that can be serialized.
// There are only a few dozen, so the unused space in the small ones does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AnyEffect {
    /// Effects at the rate of the clock, when the sound has another one.
    AtClock(Box<AtClock>),
    /// See [`EffectSettings::Compressor`].
    Compressor(Compressor),
    /// See [`EffectSettings::Echo`].
    Echo(Echo),
    /// See [`EffectSettings::Equalizer`].
    Equalizer(Equalizer),
    /// See [`EffectSettings::Limiter`].
    Limiter(Limiter),
    /// See [`EffectSettings::LongEcho`].
    LongEcho(LongEcho),
    /// See [`EffectSettings::MonoBass`].
    MonoBass(MonoBass),
    /// See [`EffectSettings::Reverb`].
    Reverb(Reverb),
    /// See [`EffectSettings::Saturation`].
    Saturation(Saturation),
    /// See [`EffectSettings::Without`].
    #[cfg(test)]
    Without(tests::Without),
}

impl AnyEffect {
    fn get_mut(&mut self) -> &mut dyn Effect {
        match self {
            Self::AtClock(chain) => &mut **chain,
            Self::Compressor(compressor) => compressor,
            Self::Echo(echo) => echo,
            Self::Equalizer(equalizer) => equalizer,
            Self::Limiter(limiter) => limiter,
            Self::LongEcho(echo) => echo,
            Self::MonoBass(mono_bass) => mono_bass,
            Self::Reverb(reverb) => reverb,
            Self::Saturation(saturation) => saturation,
            #[cfg(test)]
            Self::Without(without) => without,
        }
    }
}

/// An effect and how much of it is heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotSettings {
    /// The effect.
    pub effect: EffectSettings,
    /// From 0, only the original sound, to 1, only the effect.
    pub mix: f32,
    /// The buses whose sum the effect listens to, as they are heard: behind their effects and their
    /// level. With none it listens to the sound that it changes.
    ///
    /// Only the effects of a bus can listen to others. The mixer computes those first, so no bus can
    /// listen to itself, or to one that it feeds.
    pub listens_to: &'static [BusId],
}

impl SlotSettings {
    /// A slot in which the effect replaces the original sound.
    #[must_use]
    pub const fn only(effect: EffectSettings) -> Self {
        Self {
            effect,
            mix: 1.0,
            listens_to: &[],
        }
    }

    /// The same slot, but its effect listens to other buses.
    #[must_use]
    pub const fn listening_to(self, buses: &'static [BusId]) -> Self {
        Self {
            listens_to: buses,
            ..self
        }
    }

    pub(crate) const fn is_listening(&self) -> bool {
        !self.listens_to.is_empty()
    }
}

/// The effect slots of a track or bus, in order.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct EffectChain {
    slots: Vec<Slot>,
}

impl EffectChain {
    /// Creates the effects, silent.
    #[must_use]
    pub fn new(settings: &[SlotSettings], rate: Rate) -> Self {
        if runs_at_clock(settings, rate) {
            let slot = Slot {
                effect: AnyEffect::AtClock(Box::new(AtClock::new(settings, rate))),
                mix: 1.0,
                original: None,
                sidechain: None,
            };
            return Self { slots: vec![slot] };
        }
        let slots = settings.iter().map(|settings| Slot {
            effect: settings.effect.build(rate),
            mix: settings.mix,
            original: (settings.mix < 1.0)
                .then(|| StereoDelay::new(rate.samples(settings.effect.latency()))),
            sidechain: settings.is_listening().then(Box::default),
        });
        Self {
            slots: slots.collect(),
        }
    }

    /// Prepares for a block that has some number of samples: nothing is heard yet of what the effects
    /// listen to.
    pub(crate) fn start_block(&mut self, samples: usize) {
        for slot in &mut self.slots {
            if let AnyEffect::AtClock(chain) = &mut slot.effect {
                chain.start_block(samples);
            }
            if let Some(sidechain) = &mut slot.sidechain {
                sidechain.sound.silence(samples);
            }
        }
    }

    /// What the effect in a slot listens to in this block, if that is not its own sound. The mixer
    /// adds the other buses to it.
    pub(crate) fn sidechain_mut(&mut self, slot: usize) -> Option<&mut StereoBlock> {
        // A chain at the rate of the clock takes a single slot, which holds all the others.
        let place = slot.min(self.slots.len() - 1);
        let Slot {
            effect, sidechain, ..
        } = &mut self.slots[place];
        match effect {
            AnyEffect::AtClock(chain) => chain.sidechain_mut(slot),
            _ => sidechain.as_mut().map(|sidechain| &mut sidechain.sound),
        }
    }

    /// Runs one block of sound through every effect.
    pub fn process(&mut self, music: &Music, audio: &mut StereoBlock) {
        for slot in &mut self.slots {
            slot.process(music, audio);
        }
    }
}

/// An effect in its place on a track or bus.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Slot {
    effect: AnyEffect,
    mix: f32,
    /// Keeps the original sound in step with the effect. None if only the effect is heard.
    original: Option<StereoDelay>,
    /// The buses that the effect listens to, added up.
    sidechain: Option<Box<Sidechain>>,
}

/// Sound that only lasts for the block in which it is heard, so it is not stored.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Sidechain {
    #[serde(skip)]
    sound: StereoBlock,
}

impl Slot {
    fn process(&mut self, music: &Music, audio: &mut StereoBlock) {
        let sidechain = self.sidechain.as_ref().map(|sidechain| &sidechain.sound);
        let effect = self.effect.get_mut();
        let Some(delay) = &mut self.original else {
            effect.process(music, sidechain, audio);
            return;
        };
        let mut original = audio.clone();
        effect.process(music, sidechain, audio);
        delay.process(&mut original);
        audio.scale(Gain::constant(self.mix));
        audio.add(&original, Gain::constant(1.0 - self.mix));
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;
    use crate::{
        audio::{BLOCK, SAMPLE_RATE},
        echo::Repeats,
        test_sound::{level_at, noise, run_chain, sine},
        time::SampleTime,
    };

    /// What is left of a sound shows how well it lines up with what the effect listens to.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Without;

    impl Effect for Without {
        fn process(
            &mut self,
            _music: &Music,
            sidechain: Option<&StereoBlock>,
            audio: &mut StereoBlock,
        ) {
            let own = audio.clone();
            audio.add(sidechain.unwrap_or(&own), Gain::constant(-1.0));
        }
    }

    /// One of each, in a typical setting.
    const EVERY_EFFECT: [EffectSettings; 8] = [
        EffectSettings::Echo(EchoSettings {
            interval: NoteValue::Eighth,
            feedback: 0.5,
            lean: 0.3,
        }),
        EffectSettings::Equalizer(EqualizerSettings {
            bands: &[
                BandSettings::new(BandShape::HighPass, 30.0, 0.7),
                BandSettings {
                    movement: Some(Movement {
                        path: 1,
                        seconds: 10.0,
                        octaves: 0.3,
                        gain: 1.0,
                        q: 0.3,
                    }),
                    yields: Some(Yielding {
                        from: -40.0,
                        to: -20.0,
                        most: 2.0,
                        attack: 0.1,
                        release: 1.0,
                    }),
                    ..BandSettings::new(BandShape::Bell(-3.0), 700.0, 0.7)
                },
            ],
            trim: 1.0,
        }),
        EffectSettings::Limiter(LimiterSettings {
            boost: 1.0,
            ceiling: 0.5,
            release: 0.5,
        }),
        EffectSettings::LongEcho(LongEchoSettings {
            levels: [1.0, 0.5, 0.25],
            late: 0.0,
        }),
        EffectSettings::MonoBass,
        EffectSettings::Reverb(ReverbSettings {
            low_decay: 1.0,
            decay: 1.0,
            high_decay: 0.5,
        }),
        EffectSettings::Saturation(SaturationSettings { drive: 1.0 }),
        EffectSettings::Compressor(CompressorSettings {
            threshold: -20.0,
            ratio: 2.0,
            knee: 6.0,
            attack: 0.02,
            release: 0.25,
            lasting: Some(Lasting {
                rise: 0.5,
                fall: 2.0,
            }),
            most: 5.0,
            make_up: 2.0,
        }),
    ];

    /// Music in which the long echo repeats what it hears.
    fn music() -> Music {
        let repeats = Repeats {
            delay: 30_000,
            count: 3,
        };
        Music {
            long_echo: Some((SampleTime(0), repeats)),
            ..Music::default()
        }
    }

    #[test]
    fn blending_with_an_effect_that_looks_ahead_keeps_the_sound_whole() {
        let effect = EVERY_EFFECT[2];
        let quiet = || {
            sine(1_000.0, 0.1).map(|mut block| {
                block
                    .left
                    .iter_mut()
                    .chain(&mut block.right)
                    .for_each(|s| *s *= 0.1);
                block
            })
        };
        let heard = [0.5, 1.0].map(|mix| {
            let mut chain = EffectChain::new(
                &[SlotSettings {
                    mix,
                    ..SlotSettings::only(effect)
                }],
                Rate::CLOCK,
            );
            run_chain(&mut chain, quiet()).left
        });
        assert_eq!(heard[0][effect.latency()..], heard[1][effect.latency()..]);
        assert!(heard[0].iter().any(|s| s.abs() > 0.05));
    }

    #[test]
    fn effects_change_a_tone_equally_at_every_rate() {
        let level = |settings, hertz: u32| {
            let rate = Rate::new(hertz).expect("a rate in the range");
            let mut chain = EffectChain::new(&[SlotSettings::only(settings)], rate);
            let mut power = 0.0;
            for start in (0..375).map(|block| SampleTime(block * BLOCK as u64)) {
                let mut block = StereoBlock::SILENCE;
                block.silence(rate.block(start));
                for (sample, left) in (rate.sample(start)..).zip(&mut *block.left) {
                    let cycles = 600.0 * sample as f64 / f64::from(hertz);
                    *left = 0.6 * (TAU * cycles).sin() as f32;
                }
                chain.process(&Music::default(), &mut block);
                power += block.left.iter().map(|s| s * s).sum::<f32>();
            }
            10.0 * (power / hertz as f32).log10()
        };
        for settings in EVERY_EFFECT.into_iter().filter(|e| !e.needs_clock()) {
            let usual = level(settings, SAMPLE_RATE);
            for hertz in [Rate::LOWEST, 44_100, Rate::HIGHEST] {
                let wrong = level(settings, hertz) - usual;
                assert!(wrong.abs() < 0.1, "{settings:?} at {hertz}: {wrong} dB");
            }
        }
    }

    #[test]
    fn mix_blends_the_original_with_the_effect() {
        let settings = SlotSettings {
            mix: 0.25,
            // A fresh echo is silent, so what remains is the share of the original.
            ..SlotSettings::only(EVERY_EFFECT[0])
        };
        let mut chain = EffectChain::new(&[settings], Rate::CLOCK);
        let mut audio = StereoBlock {
            left: [0.8; BLOCK].into(),
            right: [-0.4; BLOCK].into(),
        };
        chain.process(&Music::default(), &mut audio);
        assert!(audio.left.iter().all(|s| (s - 0.6).abs() < 1e-6));
        assert!(audio.right.iter().all(|s| (s + 0.3).abs() < 1e-6));
    }

    #[test]
    fn slots_apply_in_order_with_their_own_settings() {
        let low_pass = |frequency| {
            let band = BandSettings::new(BandShape::LowPass, frequency, 0.7);
            SlotSettings::only(EffectSettings::Equalizer(EqualizerSettings {
                bands: vec![band].leak(),
                trim: 0.0,
            }))
        };
        let louder = SlotSettings::only(EffectSettings::Saturation(SaturationSettings {
            drive: 2.0,
        }));
        let level = |slots: &[SlotSettings]| {
            let mut chain = EffectChain::new(slots, Rate::CLOCK);
            let blocks = sine(3_000.0, 0.5).map(|mut block| {
                chain.process(&Music::default(), &mut block);
                block.left
            });
            level_at(&blocks.flatten().collect::<Vec<_>>(), 9_000.0)
        };
        // The harmonic of the saturation passes only a filter that comes before it.
        let filtered_first = level(&[low_pass(6_000.0), louder]);
        assert!(filtered_first > level(&[louder, low_pass(6_000.0)]) + 6.0);
        assert!(filtered_first > level(&[low_pass(1_000.0), louder]) + 6.0);
    }

    #[test]
    fn every_effect_without_a_sidechain_listens_to_its_own_sound_at_every_rate() {
        let music = music();
        let others = [Rate::LOWEST, 11_111, 44_100, SAMPLE_RATE, Rate::HIGHEST];
        for (settings, hertz) in EVERY_EFFECT
            .into_iter()
            .flat_map(|settings| others.map(|hertz| (settings, hertz)))
        {
            let rate = Rate::new(hertz).expect("a rate in the range");
            // Those that need the clock ignore the rate.
            let rate = if settings.needs_clock() {
                Rate::CLOCK
            } else {
                rate
            };
            let mut chain = EffectChain::new(&[SlotSettings::only(settings)], rate);
            let [mut told, mut deaf] = [(); 2].map(|()| settings.build(rate));
            let mut listens = false;
            for start in (0..375).map(|block| SampleTime(block * BLOCK as u64)) {
                let mut own = StereoBlock::SILENCE;
                own.silence(rate.block(start));
                let silence = own.clone();
                for (sample, left) in (rate.sample(start)..).zip(&mut *own.left) {
                    let cycles = 700.0 * sample as f64 / f64::from(rate.hertz());
                    *left = 0.6 * (TAU * cycles).sin() as f32;
                }
                let [mut heard, mut expected, mut alone] = [(); 3].map(|()| own.clone());
                chain.process(&music, &mut heard);
                told.get_mut().process(&music, Some(&own), &mut expected);
                deaf.get_mut().process(&music, Some(&silence), &mut alone);
                assert_eq!(heard, expected, "{settings:?} at {hertz}");
                listens |= heard != alone;
            }
            // Otherwise this would show nothing.
            let should = matches!(
                settings,
                EffectSettings::Compressor(_) | EffectSettings::Equalizer(_)
            );
            assert_eq!(listens, should, "{settings:?} at {hertz}");
        }
    }

    #[test]
    fn every_effect_continues_exactly_from_a_stored_copy_without_allocating() {
        for (settings, mix) in EVERY_EFFECT.into_iter().flat_map(|e| [(e, 1.0), (e, 0.5)]) {
            let slot = SlotSettings {
                mix,
                ..SlotSettings::only(settings)
            };
            let mut chain = EffectChain::new(&[slot], Rate::CLOCK);
            let mut sound = noise(1.0, 2.0);
            let music = music();
            for mut block in sound.by_ref().take(300) {
                chain.process(&music, &mut block);
            }
            let bytes = postcard::to_allocvec(&chain).expect("effects can be written");
            let mut restored: EffectChain = postcard::from_bytes(&bytes).expect("a valid copy");
            for block in sound {
                let (mut original, mut copy) = (block.clone(), block);
                let allocations =
                    allocation_counter::measure(|| chain.process(&music, &mut original));
                assert_eq!(allocations.count_total, 0, "{settings:?}");
                restored.process(&music, &mut copy);
                assert_eq!(original, copy, "{settings:?}");
            }
        }
    }

    #[test]
    fn every_effect_ends_in_true_silence() {
        for settings in EVERY_EFFECT {
            let mut effect = settings.build(Rate::CLOCK);
            let sound = noise(1.0, 0.5).chain(sine(0.0, 30.0));
            let peaks = sound.map(|mut block| {
                effect.get_mut().process(&music(), None, &mut block);
                let mut samples = block.left.iter().chain(&block.right);
                assert!(samples.all(|sample| !sample.is_subnormal()), "{settings:?}");
                block.peak()
            });
            let last_second = SAMPLE_RATE as usize / BLOCK;
            let peaks: Vec<_> = peaks.collect();
            let end = &peaks[peaks.len() - last_second..];
            assert!(end.iter().all(|&peak| peak <= 0.0), "{settings:?}");
        }
    }
}
