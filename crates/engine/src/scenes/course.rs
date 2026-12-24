//! What "Stay like this" and "Move on" do, and the temperature that results.

use serde::{Deserialize, Serialize};

use super::Amount;
use crate::{
    audio::BLOCK,
    harmony::{Chord, Mode, PitchClass},
    instruments::InstrumentSet,
    time::{SampleTime, seconds},
};

/// The highest temperature while the music stays: far too low for anything to go astray.
const STAYING: u64 = 60;

/// How long the music stays, and how long the temperature then takes to come back.
const HOLD: u64 = seconds(15 * 60);
const EASE_BACK: u64 = seconds(30 * 60);

/// How much the temperature rises when the music moves on, and how long it takes to settle.
const RISE: u64 = 420;
const SETTLE: u64 = seconds(4 * 60);

/// Time in which the harmony, and then the instruments, leave the moment behind.
pub(crate) const HARMONY_LEAVES: u64 = seconds(2 * 60);
pub(crate) const INSTRUMENTS_LEAVE: u64 = seconds(12 * 60);

/// What a moment of the music sounds like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
pub struct Moment {
    /// When it is.
    pub time: SampleTime,
    /// The key note at that moment.
    pub key: PitchClass,
    /// The scale on it.
    pub mode: Mode,
    /// The chord.
    pub chord: Chord,
    /// The instrument of every element that was heard.
    pub instruments: InstrumentSet,
}

/// Where harmony and instruments are heading.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum Course {
    /// Wherever the temperature takes them.
    #[default]
    Free,
    /// Back to this moment for 15 minutes. After that the temperature comes back over 30 minutes.
    Stay(Moment),
    /// Away from this moment, with a higher temperature for a few minutes.
    MoveOn(Moment),
}

/// Which moment the music should be near or far from at one time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Pull {
    None,
    Towards(Moment),
    Away(Moment),
}

/// The temperature as it is, which can differ from the one the listener has set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub struct Temperature {
    /// The temperature at this moment.
    pub now: Amount,
    /// Until when the music stays near one moment, if it does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holds_until: Option<SampleTime>,
}

impl Course {
    pub(super) const fn moment_mut(&mut self) -> Option<&mut Moment> {
        match self {
            Self::Free => None,
            Self::Stay(moment) | Self::MoveOn(moment) => Some(moment),
        }
    }

    /// Whether it no longer has any effect.
    pub(super) fn is_over(self, now: SampleTime) -> bool {
        match self {
            Self::Free => false,
            Self::Stay(moment) => now - moment.time >= HOLD + EASE_BACK,
            Self::MoveOn(moment) => now - moment.time >= INSTRUMENTS_LEAVE,
        }
    }

    /// Until when the music stays near one moment.
    pub(super) fn holds_until(self, now: SampleTime) -> Option<SampleTime> {
        match self {
            Self::Stay(moment) => Some(moment.time + HOLD).filter(|&end| now < end),
            _ => None,
        }
    }

    /// Where the music is drawn at a time, when moving on takes `leaving`.
    pub(crate) fn pull(self, now: SampleTime, leaving: u64) -> Pull {
        match self {
            Self::Stay(moment) if now - moment.time < HOLD => Pull::Towards(moment),
            Self::MoveOn(moment) if now - moment.time < leaving => Pull::Away(moment),
            _ => Pull::None,
        }
    }

    /// The temperature to go to, in thousandths, while the listener has set `set`.
    fn goal(self, set: Amount, now: SampleTime) -> u64 {
        let set = u64::from(set.thousandths());
        let back = |from: u64, past: u64, length: u64| {
            let past = past.min(length);
            (from * (length - past) + set * past) / length
        };
        match self {
            Self::Free => set,
            Self::Stay(moment) => {
                let past = (now - moment.time).saturating_sub(HOLD);
                back(set.min(STAYING), past, EASE_BACK)
            }
            Self::MoveOn(moment) => {
                let highest = (set + RISE).min(u64::from(Amount::MAX));
                back(highest, now - moment.time, SETTLE)
            }
        }
    }
}

/// The current temperature. It moves by a limited amount per block.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(super) struct Thermometer {
    /// In millionths.
    level: u32,
}

impl Thermometer {
    /// From one end of the scale to the other in 20 seconds.
    const STEP: u32 = (1_000_000 * BLOCK as u64 / seconds(20)) as u32;

    pub(super) fn at(set: Amount) -> Self {
        let level = u32::from(set.thousandths()) * 1000;
        Self { level }
    }

    pub(super) fn follow(&mut self, course: Course, set: Amount, now: SampleTime) {
        let goal = course.goal(set, now) as u32 * 1000;
        let lowest = self.level.saturating_sub(Self::STEP);
        self.level = goal.clamp(lowest, self.level + Self::STEP);
    }

    pub(super) const fn reading(self) -> Amount {
        Amount::permille((self.level / 1000) as u16)
    }
}
