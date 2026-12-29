//! Time on the clock, and tempo.

use std::ops::{Add, Sub};

use serde::{Deserialize, Serialize};

use crate::audio::SAMPLE_RATE;

/// A moment, counted in ticks of the clock from the start of the timeline. At the usual rate those
/// are samples.
#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(transparent)]
pub struct SampleTime(pub u64);

impl Add<u64> for SampleTime {
    type Output = Self;

    fn add(self, ticks: u64) -> Self {
        Self(self.0 + ticks)
    }
}

impl Sub for SampleTime {
    type Output = u64;

    /// Ticks from the earlier moment `other` to this one.
    fn sub(self, other: Self) -> u64 {
        self.0 - other.0
    }
}

/// A duration in ticks.
#[must_use]
pub const fn seconds(seconds: u32) -> u64 {
    seconds as u64 * SAMPLE_RATE as u64
}

/// Speed of the beat, in thousandths of a beat per minute.
///
/// A whole number, so that every processor places every beat on the same tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(try_from = "u32")]
pub struct Tempo(u32);

impl Tempo {
    /// The slowest tempo. One beat then lasts 2 seconds, the longest the shared echo can hold.
    pub const MIN: Self = Self::from_bpm(30);
    /// The fastest tempo.
    pub const MAX: Self = Self::from_bpm(120);

    /// A tempo in whole beats per minute.
    #[must_use]
    pub const fn from_bpm(bpm: u32) -> Self {
        Self(bpm * 1000)
    }

    /// The tempo in thousandths of a beat per minute.
    #[must_use]
    pub const fn milli_bpm(self) -> u32 {
        self.0
    }

    /// Length of one beat, in ticks.
    #[must_use]
    pub fn samples_per_beat(self) -> f64 {
        f64::from(SAMPLE_RATE) * 60_000.0 / f64::from(self.0)
    }

    /// This tempo moved towards `target` by at most `step` thousandths of a beat per minute.
    #[must_use]
    pub fn towards(self, target: Self, step: u32) -> Self {
        Self(
            target
                .0
                .clamp(self.0.saturating_sub(step), self.0.saturating_add(step)),
        )
    }
}

impl TryFrom<u32> for Tempo {
    type Error = TempoOutOfRange;

    fn try_from(milli_bpm: u32) -> Result<Self, TempoOutOfRange> {
        let tempo = Self(milli_bpm);
        if (Self::MIN..=Self::MAX).contains(&tempo) {
            Ok(tempo)
        } else {
            Err(TempoOutOfRange)
        }
    }
}

/// A tempo is slower or faster than the engine plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the tempo must be from 30000 to 120000 thousandths of a beat per minute")]
pub struct TempoOutOfRange;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tempo_accepts_exactly_its_range() {
        assert_eq!(Tempo::try_from(30_000), Ok(Tempo::MIN));
        assert_eq!(Tempo::try_from(120_000), Ok(Tempo::MAX));
        assert_eq!(Tempo::try_from(29_999), Err(TempoOutOfRange));
        assert_eq!(Tempo::try_from(120_001), Err(TempoOutOfRange));
    }

    #[test]
    fn tempo_glides_in_steps_and_stops_at_its_target() {
        let target = Tempo::from_bpm(61);
        let first = Tempo::from_bpm(60).towards(target, 700);
        assert_eq!(first.milli_bpm(), 60_700);
        assert_eq!(first.towards(target, 700), target);
        assert_eq!(target.towards(Tempo::from_bpm(60), 700).milli_bpm(), 60_300);
    }
}
