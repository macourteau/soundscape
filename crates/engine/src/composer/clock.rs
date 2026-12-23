//! Musical time: where the beat is, and when it reaches a position.

use serde::{Deserialize, Serialize};

use crate::{
    audio::{BLOCK, SAMPLE_RATE},
    time::{SampleTime, Tempo},
};

/// Position units in one beat. A tempo in thousandths of a beat per minute advances exactly that
/// many units per sample, so positions stay whole numbers at any tempo.
pub(super) const BEAT: u64 = 60_000 * SAMPLE_RATE as u64;

/// The unit of note values: a twelfth of a beat, which divides eighths and triplets alike.
pub(super) const TICK: u64 = BEAT / 12;

/// Every bar has four beats.
pub(super) const BAR: u64 = 4 * BEAT;

/// Fastest tempo glide, in thousandths of a beat per minute per block: 3.75 BPM in a second.
const TEMPO_STEP: u32 = 10;

/// The musical position at the start of a block, and the tempo during it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Clock {
    pub(super) time: SampleTime,
    /// Position in units of [`BEAT`].
    pub(super) position: u64,
    pub(super) tempo: Tempo,
}

impl Clock {
    /// The clock one block later, with the tempo gliding to `target`.
    pub(super) fn next_block(self, target: Tempo) -> Self {
        Self {
            time: self.time + BLOCK as u64,
            position: self.position + self.units() * BLOCK as u64,
            tempo: self.tempo.towards(target, TEMPO_STEP),
        }
    }

    /// The first sample at or after a position, if it is in this block. A position that has
    /// passed is due at once.
    pub(super) fn due(self, position: u64) -> Option<SampleTime> {
        let samples = position
            .saturating_sub(self.position)
            .div_ceil(self.units());
        (samples < BLOCK as u64).then(|| self.time + samples)
    }

    /// The stretch of this length that is in progress at the end of the block, counted from the
    /// start of the timeline. A stretch is in progress as soon as its start is [`due`](Self::due).
    pub(super) fn stretch(self, length: u64) -> u64 {
        (self.position + self.units() * (BLOCK as u64 - 1)) / length
    }

    /// The first sample at or after a position, while the tempo glides to `target`.
    pub(super) fn time_of(mut self, position: u64, target: Tempo) -> SampleTime {
        while self.tempo != target {
            if let Some(time) = self.due(position) {
                return time;
            }
            self = self.next_block(target);
        }
        self.time
            + position
                .saturating_sub(self.position)
                .div_ceil(self.units())
    }

    /// The position at a time from now on, while the tempo glides to `target`.
    pub(super) fn position_at(mut self, time: SampleTime, target: Tempo) -> u64 {
        while self.tempo != target && !self.contains(time) {
            self = self.next_block(target);
        }
        self.position + (time - self.time) * self.units()
    }

    /// Whether a time from now on is in this block.
    pub(super) fn contains(self, time: SampleTime) -> bool {
        time < self.time + BLOCK as u64
    }

    /// Position units per sample.
    fn units(self) -> u64 {
        u64::from(self.tempo.milli_bpm())
    }
}

/// A duration in samples.
pub(super) const fn seconds(seconds: u32) -> u64 {
    seconds as u64 * SAMPLE_RATE as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretch_begins_in_the_block_where_it_is_due() {
        let mut clock = Clock {
            time: SampleTime(0),
            position: 0,
            tempo: Tempo::try_from(97_123).expect("a valid tempo"),
        };
        for _ in 0..50_000 {
            let started = clock.due(clock.stretch(BEAT) * BEAT);
            assert!(started.is_some());
            assert_eq!(clock.due((clock.stretch(BEAT) + 1) * BEAT), None);
            clock = clock.next_block(clock.tempo);
        }
    }

    #[test]
    fn forecast_matches_the_beat_that_is_played() {
        for (from, to) in [(60_000, 60_000), (97_000, 33_333), (30_000, 120_000)] {
            let tempo = |milli_bpm| Tempo::try_from(milli_bpm).expect("a valid tempo");
            let target = tempo(to);
            let start = Clock {
                time: SampleTime(1280),
                position: 123_456_789,
                tempo: tempo(from),
            };
            let mut clock = start;
            for beat in 1..80 {
                let played = loop {
                    if let Some(time) = clock.due(beat * BEAT) {
                        break time;
                    }
                    clock = clock.next_block(target);
                };
                assert_eq!(start.time_of(beat * BEAT, target), played);
                let position = start.position_at(played, target);
                let one_sample = u64::from(Tempo::MAX.milli_bpm());
                assert!((beat * BEAT..beat * BEAT + one_sample).contains(&position));
            }
        }
    }
}
