//! Controls, their ranges, and the scenes that set them all at once.

mod controls;
mod course;
mod steering;
mod values;

pub use controls::{
    Amount, AmountOutOfRange, BassStyle, ControlChange, ControlError, Controls, LevelRange,
    LevelRangeReversed, MusicalControls,
};
pub use course::{Course, Moment, Temperature};
pub(crate) use course::{HARMONY_LEAVES, INSTRUMENTS_LEAVE, Pull};
pub use steering::{Change, Setting, Steering};

/// A named value for every control, with the instruments each element may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    /// The default: mostly texture, with a loose pulse and few events.
    Everyday,
    /// Drone, pads and tuned noise, with very few events.
    Still,
    /// A clear pulse, a plucked bass, and percussion in stretches.
    Pulse,
    /// Bells and glassy leads over a light bass.
    Glass,
    /// Dark, low and slow, with long bass notes.
    Deep,
    /// Stronger noise, few events and no leads.
    Cover,
}

impl Scene {
    /// Every scene.
    pub const ALL: [Self; 6] = [
        Self::Everyday,
        Self::Still,
        Self::Pulse,
        Self::Glass,
        Self::Deep,
        Self::Cover,
    ];

    /// What the listener knows it by.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Everyday => "Everyday",
            Self::Still => "Still",
            Self::Pulse => "Pulse",
            Self::Glass => "Glass",
            Self::Deep => "Deep",
            Self::Cover => "Cover",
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
            Self::Everyday => values::everyday(),
            Self::Still => values::still(),
            Self::Pulse => values::pulse(),
            Self::Glass => values::glass(),
            Self::Deep => values::deep(),
            Self::Cover => values::cover(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scene_is_found_by_the_name_that_the_page_sends() {
        let names = ["Everyday", "Still", "Pulse", "Glass", "Deep", "Cover"];
        assert_eq!(Scene::ALL.map(Scene::name), names);
        assert_eq!(names.map(Scene::named), Scene::ALL.map(Some));
        assert_eq!(Scene::named("everyday"), None);
        assert_eq!(Scene::named(""), None);
    }
}
