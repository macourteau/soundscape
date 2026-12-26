//! The value of every control in every scene: the place to tune them.
//!
//! Levels, like all amounts, are in thousandths. Half of a level is 12 dB quieter. Every scene is
//! about as loud as Everyday, which a test checks, also at a low volume. Deep may be a little quieter
//! there.

use super::{Amount, BassStyle, Controls, LevelRange};
#[allow(
    clippy::enum_glob_use,
    reason = "the lists below name nearly all of them"
)]
use crate::instruments::InstrumentId::{self, *};
use crate::{
    element::{Element, PerElement},
    harmony::{Mode, PitchClass},
    instruments::InstrumentSet,
    time::Tempo,
};

/// A value for every element, by name.
struct Each<T> {
    noise: T,
    tuned_noise: T,
    drone: T,
    pads: T,
    bass: T,
    bells: T,
    leads: T,
    percussion: T,
}

impl<T> Each<T> {
    fn map<U>(&self, value: impl Fn(&T) -> U) -> PerElement<U> {
        PerElement::from_fn(|element| {
            value(match element {
                Element::Noise => &self.noise,
                Element::TunedNoise => &self.tuned_noise,
                Element::Drone => &self.drone,
                Element::Pads => &self.pads,
                Element::Bass => &self.bass,
                Element::Bells => &self.bells,
                Element::Leads => &self.leads,
                Element::Percussion => &self.percussion,
            })
        })
    }
}

/// The lowest and the highest level of every element. It wanders between the two.
type Levels = Each<(u16, u16)>;

const OFF: (u16, u16) = (0, 0);

impl From<Levels> for PerElement<LevelRange> {
    fn from(levels: Levels) -> Self {
        levels.map(|&(low, high)| LevelRange::between(low, high))
    }
}

/// The instruments that every element may use, also one that is off: the listener can turn it on.
type Instruments = Each<&'static [InstrumentId]>;

impl From<Instruments> for PerElement<InstrumentSet> {
    fn from(instruments: Instruments) -> Self {
        instruments.map(|ids| ids.iter().copied().collect())
    }
}

// For scenes that do not need a choice of their own for an element.
const USUAL_BASSES: &[InstrumentId] = &[
    Round,
    Rubber,
    Sub,
    SlowAnalogue,
    SoftUpright,
    Palmed,
    LowTines,
    Hollow,
];
const USUAL_BELLS: &[InstrumentId] = &[
    SmallGlass,
    Bronze,
    SoftVibes,
    SingingBowl,
    RubbedGlass,
    Rosewood,
];
const USUAL_LEADS: &[InstrumentId] = &[
    SoftPluck,
    GlidingSine,
    LongPluck,
    SinePluck,
    FeltPiano,
    FeltUpright,
    GrandPiano,
    ElectricPiano,
    SoftTines,
    ThumbPiano,
    HollowHarp,
];
const USUAL_KITS: &[InstrumentId] = &[
    FeltDrums,
    HandDrums,
    PaperDrums,
    WoodDrums,
    SkinDrums,
    SoftMachine,
];

pub(super) fn everyday() -> Controls {
    Controls {
        levels: Levels {
            noise: (150, 340),
            tuned_noise: (200, 450),
            drone: (450, 680),
            pads: (550, 800),
            bass: (600, 600),
            bells: (450, 700),
            leads: (350, 600),
            percussion: OFF,
        }
        .into(),
        instruments: Instruments {
            noise: &[Brown],
            tuned_noise: &[Airy, Glassy, NightAir, Aeolian],
            drone: &[SlowOrgan, SoftReed, HollowPipe, RubbedBowl],
            pads: &[
                WarmAnalogue,
                BowedMetal,
                SoftStrings,
                BreathFlutes,
                HollowWood,
                DriftingPulse,
                DistantHorns,
            ],
            bass: &[
                Round,
                Rubber,
                Sub,
                SlowAnalogue,
                SoftUpright,
                Palmed,
                LowTines,
                Hollow,
                WarmSub,
            ],
            bells: USUAL_BELLS,
            leads: USUAL_LEADS,
            percussion: USUAL_KITS,
        }
        .into(),
        brightness: Amount::permille(460),
        tempo: Tempo::from_bpm(60),
        eventfulness: Amount::permille(460),
        temperature: Amount::permille(420),
        pulse: Amount::permille(300),
        bass_style: BassStyle::Long,
        key: PitchClass::D,
        mode: Mode::Dorian,
        key_may_change: false,
        mode_may_change: true,
        reverb: Amount::permille(600),
        echo: Amount::permille(450),
    }
}

/// Drone, pads and tuned noise, with hardly an event. The drone has the low range to itself.
pub(super) fn still() -> Controls {
    Controls {
        levels: Levels {
            noise: (100, 220),
            tuned_noise: (400, 620),
            drone: (270, 660),
            pads: (440, 860),
            bass: OFF,
            bells: (300, 450),
            leads: OFF,
            percussion: OFF,
        }
        .into(),
        instruments: Instruments {
            noise: &[Brown, FarWind],
            tuned_noise: &[Airy, Glassy, NightAir, Aeolian],
            drone: &[BreathingOrgan, BreathingReed, RubbedBowl, BlownBottle],
            pads: &[WarmAnalogue, BowedMetal, BreathFlutes, HollowWood],
            bass: USUAL_BASSES,
            bells: &[SmallGlass, Bronze, SingingBowl, RubbedGlass],
            leads: USUAL_LEADS,
            percussion: USUAL_KITS,
        }
        .into(),
        brightness: Amount::permille(340),
        tempo: Tempo::from_bpm(52),
        eventfulness: Amount::permille(100),
        temperature: Amount::permille(220),
        pulse: Amount::permille(50),
        bass_style: BassStyle::Long,
        key: PitchClass::D,
        mode: Mode::Major,
        key_may_change: false,
        mode_may_change: true,
        reverb: Amount::permille(750),
        echo: Amount::permille(250),
    }
}

/// A clear pulse from a plucked bass, and percussion in stretches.
pub(super) fn pulse() -> Controls {
    Controls {
        levels: Levels {
            noise: (100, 230),
            tuned_noise: (180, 380),
            drone: (220, 560),
            pads: (360, 840),
            bass: (680, 740),
            bells: (350, 550),
            leads: (350, 550),
            percussion: (640, 850),
        }
        .into(),
        instruments: Instruments {
            noise: &[Brown],
            tuned_noise: &[Airy, Glassy, Aeolian],
            drone: &[BreathingOrgan, BreathingReed, HollowPipe],
            pads: &[
                WarmAnalogue,
                BowedMetal,
                SoftStrings,
                HollowWood,
                DriftingPulse,
                DistantHorns,
            ],
            bass: &[
                Rubber,
                Velvet,
                Reedy,
                Upright,
                SoftUpright,
                Palmed,
                LowTines,
            ],
            bells: &[SmallGlass, Bronze, SoftVibes, Rosewood],
            leads: &[
                SoftPluck,
                FeltPiano,
                ElectricPiano,
                SoftTines,
                ThumbPiano,
                HollowHarp,
            ],
            percussion: USUAL_KITS,
        }
        .into(),
        brightness: Amount::permille(550),
        tempo: Tempo::from_bpm(76),
        eventfulness: Amount::permille(350),
        temperature: Amount::permille(450),
        pulse: Amount::permille(850),
        bass_style: BassStyle::Plucked,
        key: PitchClass::D,
        mode: Mode::Dorian,
        key_may_change: false,
        mode_may_change: true,
        reverb: Amount::permille(650),
        echo: Amount::permille(500),
    }
}

/// Glass bowls and gliding leads up high, over a light bass.
pub(super) fn glass() -> Controls {
    Controls {
        levels: Levels {
            noise: (130, 260),
            tuned_noise: (350, 550),
            drone: (183, 448),
            pads: (365, 825),
            bass: (420, 500),
            bells: (550, 760),
            leads: (500, 700),
            percussion: OFF,
        }
        .into(),
        instruments: Instruments {
            noise: &[Brown],
            tuned_noise: &[Glassy, Aeolian, Frost],
            drone: &[BreathingOrgan, BreathingReed, HummingString],
            pads: &[BowedMetal, BreathFlutes, DriftingPulse],
            bass: &[Round, Rubber, Sub, SlowAnalogue, SoftUpright, Hollow],
            bells: &[SmallGlass, SoftVibes, SingingBowl, RubbedGlass],
            leads: &[
                GlidingSine,
                GlidingString,
                LongPluck,
                SinePluck,
                ElectricPiano,
                SoftTines,
                HollowHarp,
                HollowGlide,
            ],
            percussion: USUAL_KITS,
        }
        .into(),
        brightness: Amount::permille(800),
        tempo: Tempo::from_bpm(58),
        eventfulness: Amount::permille(720),
        temperature: Amount::permille(500),
        pulse: Amount::permille(200),
        bass_style: BassStyle::Long,
        key: PitchClass::D,
        mode: Mode::Lydian,
        key_may_change: false,
        mode_may_change: true,
        reverb: Amount::permille(750),
        echo: Amount::permille(400),
    }
}

/// Dark, low and slow, on long bass notes.
pub(super) fn deep() -> Controls {
    Controls {
        levels: Levels {
            noise: (150, 300),
            tuned_noise: (100, 280),
            drone: (465, 660),
            pads: (420, 680),
            bass: (780, 880),
            bells: (240, 385),
            leads: (210, 370),
            percussion: OFF,
        }
        .into(),
        instruments: Instruments {
            noise: &[Brown, FarWind],
            tuned_noise: &[Airy, NightAir],
            drone: &[SlowOrgan, SoftReed, HollowPipe, RubbedBowl],
            pads: &[WarmAnalogue, HollowWood, DistantHorns],
            bass: &[
                Round,
                Rubber,
                Sub,
                Velvet,
                Reedy,
                SlowAnalogue,
                SoftUpright,
                WarmSub,
                Hollow,
            ],
            bells: &[Bronze, SingingBowl, Rosewood],
            leads: &[GlidingSine, LongPluck, SinePluck, FeltPiano, FeltUpright],
            percussion: USUAL_KITS,
        }
        .into(),
        brightness: Amount::permille(120),
        tempo: Tempo::from_bpm(46),
        eventfulness: Amount::permille(220),
        temperature: Amount::permille(300),
        pulse: Amount::permille(100),
        bass_style: BassStyle::Long,
        // The lowest notes of the bass are A and its neighbours.
        key: PitchClass::D.up(7),
        mode: Mode::Minor,
        key_may_change: false,
        mode_may_change: true,
        reverb: Amount::permille(650),
        echo: Amount::permille(250),
    }
}

/// More noise than the other scenes, with few events and no leads. The noise is still soft enough
/// for hours. The listener can raise it by up to 14 dB to hide a room.
pub(super) fn cover() -> Controls {
    Controls {
        levels: Levels {
            noise: (390, 480),
            tuned_noise: (330, 480),
            drone: (480, 700),
            pads: (480, 700),
            bass: (540, 590),
            bells: (300, 420),
            leads: OFF,
            percussion: OFF,
        }
        .into(),
        instruments: Instruments {
            noise: &[Brown, FarWind],
            tuned_noise: &[Airy, NightAir],
            drone: &[SlowOrgan, SoftReed, HollowPipe],
            pads: &[
                WarmAnalogue,
                BowedMetal,
                SoftStrings,
                BreathFlutes,
                HollowWood,
                DriftingPulse,
                DistantHorns,
            ],
            bass: USUAL_BASSES,
            bells: USUAL_BELLS,
            leads: USUAL_LEADS,
            percussion: USUAL_KITS,
        }
        .into(),
        brightness: Amount::permille(400),
        tempo: Tempo::from_bpm(56),
        eventfulness: Amount::permille(120),
        temperature: Amount::permille(250),
        pulse: Amount::permille(200),
        bass_style: BassStyle::Long,
        key: PitchClass::D,
        mode: Mode::Mixolydian,
        key_may_change: false,
        mode_may_change: true,
        reverb: Amount::permille(850),
        echo: Amount::permille(250),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use super::*;
    use crate::{
        Engine,
        audio::{BLOCK, SAMPLE_RATE},
        mixer::BusId,
        scenes::Scene,
        test_sound::Recording,
    };

    const SECONDS: usize = 60;

    /// The first minute of a piece: what comes out, and as much of the mix before the master.
    fn play(seed: u32, controls: Controls) -> [Recording; 2] {
        let mut engine = Engine::new(seed, controls);
        let late = (engine.output_latency() - engine.mix_latency()) / BLOCK;
        let blocks = SECONDS * SAMPLE_RATE as usize / BLOCK;
        let [mut output, mut mix] = [(); 2].map(|()| Recording::default());
        for block in 0..blocks + late {
            engine.render();
            if block >= late {
                output.left.extend(&engine.output().left);
                output.right.extend(&engine.output().right);
            }
            if block < blocks {
                mix.left.extend(&engine.mix().left);
                mix.right.extend(&engine.mix().right);
            }
        }
        [output, mix]
    }

    /// How loud a scene is.
    #[derive(Debug, Clone, Copy)]
    struct Measured {
        /// In LUFS.
        loudness: f32,
        /// In decibels with the A-weighting.
        at_low_volume: f32,
        /// The highest before the master.
        peak: f32,
    }

    fn measure(scene: Scene) -> Measured {
        let [output, mix] = play(3, scene.controls());
        // The opening is quieter, because it swells.
        let usual = output.between(20.0, SECONDS as f32);
        Measured {
            loudness: usual.loudness(),
            at_low_volume: usual.a_weighted(),
            peak: mix.peak(),
        }
    }

    /// Each scene has its own test, so that they run side by side.
    fn assert_is_like_everyday(scene: Scene) {
        static EVERYDAY: OnceLock<Measured> = OnceLock::new();
        let everyday = *EVERYDAY.get_or_init(|| measure(Scene::Everyday));
        let it = match scene {
            Scene::Everyday => everyday,
            _ => measure(scene),
        };
        println!("{scene:?}: {it:.2?}; Everyday: {everyday:.2?}");
        assert!((it.loudness - everyday.loudness).abs() < 2.0);
        // Two scenes that are equally loud by the measure above are not so at a low volume if one
        // of them has most of its power in the lows.
        // Deep was preferred with a bass that leads and hardly any tuned noise, although it is 4 to
        // 4.6 dB quieter then.
        let apart = if scene == Scene::Deep { 5.0 } else { 4.0 };
        assert!((it.at_low_volume - everyday.at_low_volume).abs() < apart);
        // The master doubles it, so the limiter, whose ceiling is 0.89, never acts.
        assert!(it.peak < 0.44);
    }

    /// How much of the time the limiter works, and by how many decibels at most.
    fn limited(output: &Recording, mix: &Recording) -> (f32, f32) {
        // Both sides get the same gain.
        let blocks = output.left.chunks(BLOCK).zip(mix.left.chunks(BLOCK));
        let power = |samples: &[f32]| samples.iter().map(|s| s * s).sum::<f32>();
        let gains = blocks.map(|(output, mix)| 10.0 * (power(output) / power(mix)).log10());
        let mut gains: Vec<_> = gains.collect();
        gains.sort_by(f32::total_cmp);
        // The usual gain is that of the master while its limiter rests.
        let usual = gains[gains.len() / 2];
        let limited = gains.partition_point(|&gain| gain < usual - 0.1);
        (limited as f32 / gains.len() as f32, gains[0] - usual)
    }

    #[test]
    fn one_slider_at_its_maximum_hardly_wakes_the_limiter() {
        // The highest peaks of the first minute, out of 40 seeds and every slider of every scene.
        let mut highest: f32 = 0.0;
        for (scene, element, seed) in [
            (Scene::Glass, Element::Drone, 1),
            (Scene::Glass, Element::Bells, 5),
            (Scene::Glass, Element::Bass, 36),
            (Scene::Pulse, Element::Bells, 15),
            (Scene::Pulse, Element::Percussion, 24),
        ] {
            let mut controls = scene.controls();
            controls.levels[element] = LevelRange::between(1000, 1000);
            let [output, mix] = play(seed, controls);
            let (share, deepest) = limited(&output, &mix);
            let peak = mix.peak();
            println!(
                "{scene:?}, {element:?}: peak {peak:.3}, {share:.4} of the time, by up to {deepest:.1} dB"
            );
            highest = highest.max(peak);
            assert!(share < 0.02, "{scene:?}, {element:?}: {share}");
            assert!(deepest > -2.0, "{scene:?}, {element:?}: {deepest}");
        }
        // Doubled by the master, this would pass the ceiling of the limiter if the saturation did not
        // round it. Whatever changes the music brings the peaks to other seeds, and then this would
        // test nothing.
        assert!(highest > 0.445, "find louder seeds: {highest}");
    }

    #[test]
    fn every_slider_at_its_maximum_is_louder_and_hardly_wakes_the_limiter() {
        for (scene, seed) in [(Scene::Glass, 7), (Scene::Pulse, 1), (Scene::Deep, 3)] {
            let mut controls = scene.controls();
            let [usual, _] = play(seed, controls);
            controls.levels = PerElement::from_fn(|_| LevelRange::between(1000, 1000));
            let [output, mix] = play(seed, controls);
            let (share, deepest) = limited(&output, &mix);
            let louder = [output, usual].map(|heard| heard.between(20.0, SECONDS as f32));
            let [all, usual] = louder.map(|heard| heard.loudness());
            println!("{scene:?}: {usual:.1} to {all:.1} LUFS, {share:.4}, {deepest:.1} dB");
            assert!(all > usual + 4.0, "{scene:?}: {usual} to {all}");
            assert!(share < 0.02, "{scene:?}: {share}");
            assert!(deepest > -2.0, "{scene:?}: {deepest}");
        }
    }

    #[test]
    fn everyday_is_far_from_clipping() {
        assert_is_like_everyday(Scene::Everyday);
    }

    #[test]
    fn still_is_about_as_loud_as_everyday() {
        assert_is_like_everyday(Scene::Still);
    }

    #[test]
    fn pulse_is_about_as_loud_as_everyday() {
        assert_is_like_everyday(Scene::Pulse);
    }

    #[test]
    fn glass_is_about_as_loud_as_everyday() {
        assert_is_like_everyday(Scene::Glass);
    }

    #[test]
    fn deep_is_about_as_loud_as_everyday() {
        assert_is_like_everyday(Scene::Deep);
    }

    #[test]
    fn cover_is_about_as_loud_as_everyday() {
        assert_is_like_everyday(Scene::Cover);
    }

    #[test]
    fn noise_of_cover_leaves_the_music_in_front() {
        let mut engine = Engine::new(3, Scene::Cover.controls());
        let [mut noise, mut mix] = [(); 2].map(|()| Recording::default());
        for _ in 0..SECONDS * SAMPLE_RATE as usize / BLOCK {
            engine.render();
            let noise_alone = engine.stem(BusId::Element(Element::Noise));
            for (heard, block) in [(&mut noise, noise_alone), (&mut mix, engine.mix())] {
                heard.left.extend(&block.left);
                heard.right.extend(&block.right);
            }
        }
        let [noise, mix] = [noise, mix].map(|heard| heard.between(20.0, SECONDS as f32).loudness());
        let below = mix - noise;
        println!("{below:.1} dB below the mix");
        // It still hides quiet sounds in the room. In Everyday it is about 20 dB below.
        assert!((7.0..14.0).contains(&below), "{below}");
    }

    #[test]
    fn every_element_of_every_scene_has_instruments_of_its_own() {
        for scene in Scene::ALL {
            for (element, &allowed) in scene.controls().instruments.iter() {
                assert!(!allowed.is_empty(), "{scene:?}, {element:?}");
                let own = InstrumentSet::all_for(element);
                assert!(allowed.is_subset_of(own), "{scene:?}, {element:?}");
            }
        }
    }

    #[test]
    fn every_instrument_is_heard_in_some_scene() {
        let is_heard = |id: InstrumentId| {
            let element = id.definition().element;
            Scene::ALL.into_iter().any(|scene| {
                let controls = scene.controls();
                controls.levels[element].is_on() && controls.instruments[element].contains(id)
            })
        };
        let unheard: Vec<_> = InstrumentId::ALL
            .into_iter()
            .filter(|&id| !is_heard(id))
            .collect();
        assert!(unheard.is_empty(), "{unheard:?}");
    }
}
