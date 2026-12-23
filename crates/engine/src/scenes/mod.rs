//! Controls, their ranges, and the scenes that set them all at once.

mod controls;
mod course;
mod steering;

pub use controls::{
    Amount, AmountOutOfRange, BassStyle, ControlChange, ControlError, Controls, LevelRange,
    LevelRangeReversed, MusicalControls,
};
pub use course::{Course, Moment, Temperature};
pub(crate) use course::{HARMONY_LEAVES, INSTRUMENTS_LEAVE, Pull};
pub use steering::{Change, Setting, Steering};

use crate::{
    element::{Element, PerElement},
    harmony::{Mode, PitchClass},
    instruments::InstrumentSet,
    time::Tempo,
};

/// A named value for every control, with the instruments each element may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    /// The default: mostly texture, with a loose pulse and few events.
    Everyday,
}

impl Scene {
    /// Every scene.
    pub const ALL: [Self; 1] = [Self::Everyday];

    /// What the listener knows it by.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Everyday => "Everyday",
        }
    }

    /// The scene of this name, if there is one.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scene| scene.name() == name)
    }

    /// The value of every control in this scene.
    #[must_use]
    pub fn controls(self) -> Controls {
        match self {
            Self::Everyday => Controls {
                levels: PerElement::from_fn(|element| match element {
                    Element::Noise => LevelRange::between(150, 340),
                    Element::TunedNoise => LevelRange::between(200, 450),
                    Element::Drone => LevelRange::between(450, 680),
                    Element::Bass => LevelRange::between(600, 600),
                    Element::Pads => LevelRange::between(550, 800),
                    Element::Bells => LevelRange::between(450, 700),
                    Element::Leads => LevelRange::between(350, 600),
                    Element::Percussion => LevelRange::between(0, 0),
                }),
                instruments: PerElement::from_fn(InstrumentSet::all_for),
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
            },
        }
    }
}
