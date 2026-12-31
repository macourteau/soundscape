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
    use super::*;
    use crate::scenes::Scene;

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
