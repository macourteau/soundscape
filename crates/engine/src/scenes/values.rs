//! The value of every control in every scene: the place to tune them.
//!
//! Levels, like all amounts, are in thousandths. Half of a level is 12 dB quieter. Every scene is
//! about as loud as Everyday, also at a low volume, which a test checks.

use super::{Amount, BassStyle, Controls, LevelRange};
use crate::{
    element::{Element, PerElement},
    harmony::{Mode, PitchClass},
    instruments::{InstrumentId, InstrumentSet},
    time::Tempo,
};

/// The lowest and the highest level of every element. It wanders between the two.
struct Levels {
    noise: (u16, u16),
    tuned_noise: (u16, u16),
    drone: (u16, u16),
    pads: (u16, u16),
    bass: (u16, u16),
    bells: (u16, u16),
    leads: (u16, u16),
    percussion: (u16, u16),
}

const OFF: (u16, u16) = (0, 0);

impl From<Levels> for PerElement<LevelRange> {
    fn from(levels: Levels) -> Self {
        Self::from_fn(|element| {
            let (low, high) = match element {
                Element::Noise => levels.noise,
                Element::TunedNoise => levels.tuned_noise,
                Element::Drone => levels.drone,
                Element::Pads => levels.pads,
                Element::Bass => levels.bass,
                Element::Bells => levels.bells,
                Element::Leads => levels.leads,
                Element::Percussion => levels.percussion,
            };
            LevelRange::between(low, high)
        })
    }
}

/// Instruments with so much character that only the scenes that list them have them.
const ONLY_WHERE_LISTED: [InstrumentId; 3] = [
    InstrumentId::Velvet,
    InstrumentId::Reedy,
    InstrumentId::GlidingString,
];

/// Lets every element use all of its instruments but those that are [`ONLY_WHERE_LISTED`], except
/// that elements with an instrument in this list use only what is listed.
fn all_but_where_listed(list: &[InstrumentId]) -> PerElement<InstrumentSet> {
    let list: InstrumentSet = list.iter().copied().collect();
    PerElement::from_fn(|element| {
        let all = InstrumentSet::all_for(element);
        let listed = all.common(list);
        if listed.is_empty() {
            ONLY_WHERE_LISTED
                .into_iter()
                .fold(all, InstrumentSet::without)
        } else {
            listed
        }
    })
}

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
        instruments: all_but_where_listed(&[InstrumentId::SlowOrgan, InstrumentId::SoftReed]),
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
        instruments: all_but_where_listed(&[
            InstrumentId::BreathingOrgan,
            InstrumentId::BreathingReed,
        ]),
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
        instruments: all_but_where_listed(&[
            InstrumentId::Rubber,
            InstrumentId::Velvet,
            InstrumentId::Reedy,
            InstrumentId::BreathingOrgan,
            InstrumentId::BreathingReed,
            InstrumentId::SoftPluck,
            InstrumentId::GlidingSine,
        ]),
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
            drone: (200, 490),
            pads: (400, 900),
            bass: (420, 500),
            bells: (550, 760),
            leads: (500, 700),
            percussion: OFF,
        }
        .into(),
        instruments: all_but_where_listed(&[
            InstrumentId::Glassy,
            InstrumentId::BreathingOrgan,
            InstrumentId::BreathingReed,
            InstrumentId::BowedMetal,
            InstrumentId::SmallGlass,
            InstrumentId::LongPluck,
            InstrumentId::SinePluck,
            InstrumentId::GlidingSine,
            InstrumentId::GlidingString,
        ]),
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
            tuned_noise: (300, 480),
            drone: (480, 680),
            pads: (500, 740),
            bass: (690, 780),
            bells: (320, 480),
            leads: (300, 450),
            percussion: OFF,
        }
        .into(),
        instruments: all_but_where_listed(&[
            InstrumentId::Airy,
            InstrumentId::SlowOrgan,
            InstrumentId::SoftReed,
            InstrumentId::WarmAnalogue,
            InstrumentId::Bronze,
            InstrumentId::Round,
            InstrumentId::Rubber,
            InstrumentId::Sub,
            InstrumentId::SlowAnalogue,
            InstrumentId::Velvet,
            InstrumentId::Reedy,
        ]),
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
        reverb: Amount::permille(850),
        echo: Amount::permille(250),
    }
}

/// Strong noise that covers a room, with few events and no leads.
pub(super) fn cover() -> Controls {
    Controls {
        levels: Levels {
            noise: (700, 800),
            tuned_noise: (400, 580),
            drone: (400, 600),
            pads: (400, 600),
            bass: (450, 500),
            bells: (300, 420),
            leads: OFF,
            percussion: OFF,
        }
        .into(),
        instruments: all_but_where_listed(&[
            InstrumentId::Airy,
            InstrumentId::SlowOrgan,
            InstrumentId::SoftReed,
        ]),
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
                output.left.extend(engine.output().left);
                output.right.extend(engine.output().right);
            }
            if block < blocks {
                mix.left.extend(engine.mix().left);
                mix.right.extend(engine.mix().right);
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
        assert!((it.at_low_volume - everyday.at_low_volume).abs() < 4.0);
        // The master doubles it, so the limiter, whose ceiling is 0.89, never acts.
        assert!(it.peak < 0.44);
    }

    #[test]
    fn one_slider_at_its_maximum_hardly_wakes_the_limiter() {
        // The highest peaks of the first minute, out of 40 seeds and every slider of every scene.
        for (scene, element, seed) in [
            (Scene::Deep, Element::Bells, 22),
            (Scene::Glass, Element::Drone, 15),
            (Scene::Pulse, Element::Bells, 35),
            (Scene::Still, Element::Drone, 15),
        ] {
            let mut controls = scene.controls();
            controls.levels[element] = LevelRange::between(1000, 1000);
            let [output, mix] = play(seed, controls);
            // Both sides get the same gain.
            let blocks = output.left.chunks(BLOCK).zip(mix.left.chunks(BLOCK));
            let power = |samples: &[f32]| samples.iter().map(|s| s * s).sum::<f32>();
            let gains = blocks.map(|(output, mix)| 10.0 * (power(output) / power(mix)).log10());
            let mut gains: Vec<_> = gains.collect();
            gains.sort_by(f32::total_cmp);
            // The usual gain is that of the master while its limiter rests.
            let usual = gains[gains.len() / 2];
            let limited = gains.partition_point(|&gain| gain < usual - 0.1);
            let share = limited as f32 / gains.len() as f32;
            let deepest = gains[0] - usual;
            println!("{scene:?}, {element:?}: {share:.4} of the time, by up to {deepest:.1} dB");
            assert!(share < 0.02, "{scene:?}, {element:?}: {share}");
            assert!(deepest > -2.0, "{scene:?}, {element:?}: {deepest}");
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
    fn listed_instruments_limit_only_their_own_element() {
        let allowed = all_but_where_listed(&[InstrumentId::Round, InstrumentId::Sub]);
        for (element, &allowed) in allowed.iter() {
            let expected = if element == Element::Bass {
                [InstrumentId::Round, InstrumentId::Sub]
                    .into_iter()
                    .collect()
            } else {
                // One of the instruments that have to be listed.
                InstrumentSet::all_for(element).without(InstrumentId::GlidingString)
            };
            assert_eq!(allowed, expected);
        }
    }
}
