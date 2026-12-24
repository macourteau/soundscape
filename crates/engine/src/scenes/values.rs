//! The value of every control in every scene: the place to tune them.
//!
//! Levels, like all amounts, are in thousandths. Half of a level is 12 dB quieter. Every scene is
//! about as loud as Everyday, which a test checks.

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
        echo: Amount::permille(350),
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
            bass: (740, 800),
            bells: (350, 550),
            leads: (350, 550),
            percussion: (550, 750),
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
        reverb: Amount::permille(450),
        echo: Amount::permille(450),
    }
}

/// Glass bowls and gliding leads up high, over a light bass.
pub(super) fn glass() -> Controls {
    Controls {
        levels: Levels {
            noise: (80, 180),
            tuned_noise: (350, 550),
            drone: (200, 490),
            pads: (360, 840),
            bass: (420, 500),
            bells: (650, 900),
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
        echo: Amount::permille(500),
    }
}

/// Dark, low and slow, on long bass notes.
pub(super) fn deep() -> Controls {
    Controls {
        levels: Levels {
            noise: (150, 300),
            tuned_noise: (100, 280),
            drone: (480, 680),
            pads: (400, 650),
            bass: (780, 880),
            bells: (250, 400),
            leads: (200, 350),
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
        reverb: Amount::permille(700),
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
        reverb: Amount::permille(500),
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

    /// The loudness of a scene in LUFS, and the highest peak before the master.
    fn measure(scene: Scene) -> (f32, f32) {
        const SECONDS: usize = 60;
        let mut engine = Engine::new(3, scene.controls());
        let mut heard = Recording::default();
        let mut peak: f32 = 0.0;
        for _ in 0..SECONDS * SAMPLE_RATE as usize / BLOCK {
            let block = engine.render();
            heard.left.extend(block.left);
            heard.right.extend(block.right);
            peak = peak.max(engine.mix().peak());
        }
        // The opening is quieter, because it swells.
        (heard.between(20.0, SECONDS as f32).loudness(), peak)
    }

    /// Each scene has its own test, so that they run side by side.
    fn assert_is_like_everyday(scene: Scene) {
        static EVERYDAY: OnceLock<(f32, f32)> = OnceLock::new();
        let usual = *EVERYDAY.get_or_init(|| measure(Scene::Everyday));
        let (loudness, peak) = match scene {
            Scene::Everyday => usual,
            _ => measure(scene),
        };
        let (everyday, _) = usual;
        println!("{scene:?}: {loudness:.1} LUFS, peak {peak:.2}; Everyday: {everyday:.1} LUFS");
        assert!((loudness - everyday).abs() < 2.0, "{loudness} {everyday}");
        // The master doubles it, so the limiter, whose ceiling is 0.89, never acts.
        assert!(peak < 0.44, "{peak}");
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
