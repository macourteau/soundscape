//! Musical time: where the beat is, and when it reaches a position.

use serde::{Deserialize, Serialize};

use crate::{
    audio::{BLOCK, SAMPLE_RATE},
    time::{SampleTime, Tempo},
};

/// Fastest tempo glide, in thousandths of a beat per minute per block: 3.75 BPM in a second.
const TEMPO_STEP: u32 = 10;

/// The beat at one moment: the time, the position in bars and beats, and the tempo.
///
/// The engine keeps the only one that runs. The composer, instruments, effects and MIDI files all
/// get theirs from it, so they agree on every beat to the tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transport {
    time: SampleTime,
    position: u64,
    tempo: Tempo,
}

impl Transport {
    /// Position units in one beat. A tempo in thousandths of a beat per minute advances exactly
    /// that many units per tick, so positions stay whole numbers at any tempo.
    pub const BEAT: u64 = 60_000 * SAMPLE_RATE as u64;

    /// Every bar has four beats.
    pub const BAR: u64 = 4 * Self::BEAT;

    /// The start of a timeline, which is the start of a bar.
    #[must_use]
    pub const fn start(tempo: Tempo) -> Self {
        Self {
            time: SampleTime(0),
            position: 0,
            tempo,
        }
    }

    /// The beat at a moment, from its [parts](Self::position).
    #[must_use]
    pub const fn new(time: SampleTime, position: u64, tempo: Tempo) -> Self {
        Self {
            time,
            position,
            tempo,
        }
    }

    /// The moment.
    #[must_use]
    pub const fn time(self) -> SampleTime {
        self.time
    }

    /// Distance from the start of the timeline, in units of [`BEAT`](Self::BEAT).
    #[must_use]
    pub const fn position(self) -> u64 {
        self.position
    }

    /// Speed of the beat.
    #[must_use]
    pub const fn tempo(self) -> Tempo {
        self.tempo
    }

    /// How much has passed of the present group of `bars` bars, from 0 to just below 1.
    #[must_use]
    pub fn phase(self, bars: u32) -> f64 {
        let length = u64::from(bars) * Self::BAR;
        (self.position % length) as f64 / length as f64
    }

    /// Another moment, earlier or later, at the same tempo.
    #[must_use]
    pub fn at(self, time: SampleTime) -> Self {
        let position = if time >= self.time {
            self.position + (time - self.time) * self.units()
        } else {
            self.position - (self.time - time) * self.units()
        };
        Self {
            time,
            position,
            ..self
        }
    }

    /// The same moment with the tempo of its block, which glides to `target`. The first block
    /// has no tempo to glide from and starts at the target.
    #[must_use]
    pub fn steer(self, target: Tempo) -> Self {
        let tempo = if self.position == 0 {
            target
        } else {
            self.tempo.towards(target, TEMPO_STEP)
        };
        Self { tempo, ..self }
    }

    /// The end of the block that starts here.
    #[must_use]
    pub fn after_block(self) -> Self {
        self.at(self.time + BLOCK as u64)
    }

    /// The first tick at or after a position, if it is in this block. A position that has
    /// passed is due at once.
    pub(crate) fn due(self, position: u64) -> Option<SampleTime> {
        let ticks = position
            .saturating_sub(self.position)
            .div_ceil(self.units());
        (ticks < BLOCK as u64).then(|| self.time + ticks)
    }

    /// The stretch of this length that is in progress at the end of the block, counted from the
    /// start of the timeline. A stretch is in progress as soon as its start is [`due`](Self::due).
    pub(crate) fn stretch(self, length: u64) -> u64 {
        (self.position + self.units() * (BLOCK as u64 - 1)) / length
    }

    /// The first tick at or after a position, while the tempo glides to `target`.
    pub(crate) fn time_of(mut self, position: u64, target: Tempo) -> SampleTime {
        while self.tempo != target {
            if let Some(time) = self.due(position) {
                return time;
            }
            self = self.after_block().steer(target);
        }
        self.time
            + position
                .saturating_sub(self.position)
                .div_ceil(self.units())
    }

    /// The position at a time from now on, while the tempo glides to `target`.
    pub(crate) fn position_at(mut self, time: SampleTime, target: Tempo) -> u64 {
        while self.tempo != target && !self.contains(time) {
            self = self.after_block().steer(target);
        }
        self.at(time).position
    }

    /// Whether a time from now on is in this block.
    pub(crate) fn contains(self, time: SampleTime) -> bool {
        time < self.time + BLOCK as u64
    }

    /// Position units per tick.
    fn units(self) -> u64 {
        u64::from(self.tempo.milli_bpm())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEAT: u64 = Transport::BEAT;

    fn tempo(milli_bpm: u32) -> Tempo {
        Tempo::try_from(milli_bpm).expect("a valid tempo")
    }

    #[test]
    fn bars_and_beats_fall_on_their_exact_ticks() {
        // A beat at 60 BPM lasts 48000 ticks.
        let start = Transport::start(Tempo::from_bpm(60));
        let phase = |beats: u64| start.at(SampleTime(beats * 48_000)).phase(2);
        assert_eq!([0, 2, 7, 8, 804].map(phase), [0.0, 0.25, 0.875, 0.0, 0.5]);
        assert_eq!(start.at(SampleTime(12_000)).position(), BEAT / 4);
    }

    #[test]
    fn earlier_and_later_moments_lead_back() {
        let moment = Transport::start(tempo(97_123)).at(SampleTime(1_000_003));
        for time in [0, 999_999, 1_000_003, 5_000_000] {
            assert_eq!(moment.at(SampleTime(time)).at(moment.time), moment);
        }
    }

    #[test]
    fn tempo_glides_except_at_the_very_start() {
        let first = Transport::start(Tempo::MIN).steer(Tempo::MAX);
        assert_eq!(first.tempo, Tempo::MAX);
        let second = first.after_block().steer(Tempo::MIN);
        assert_eq!(second.tempo, tempo(119_990));
        assert_eq!(second.position, 128 * 120_000);
        assert_eq!(second.after_block().position, 128 * (120_000 + 119_990));
    }

    #[test]
    fn stretch_begins_in_the_block_where_it_is_due() {
        let mut now = Transport::start(tempo(97_123));
        for _ in 0..50_000 {
            let started = now.due(now.stretch(BEAT) * BEAT);
            assert!(started.is_some());
            assert_eq!(now.due((now.stretch(BEAT) + 1) * BEAT), None);
            now = now.after_block();
        }
    }

    #[test]
    fn forecast_matches_the_beat_that_is_played() {
        for (from, to) in [(60_000, 60_000), (97_000, 33_333), (30_000, 120_000)] {
            let target = tempo(to);
            let start = Transport {
                time: SampleTime(1280),
                position: 123_456_789,
                tempo: tempo(from),
            };
            let mut now = start;
            for beat in 1..80 {
                let played = loop {
                    if let Some(time) = now.due(beat * BEAT) {
                        break time;
                    }
                    now = now.after_block().steer(target);
                };
                assert_eq!(start.time_of(beat * BEAT, target), played);
                let position = start.position_at(played, target);
                let one_sample = u64::from(Tempo::MAX.milli_bpm());
                assert!((beat * BEAT..beat * BEAT + one_sample).contains(&position));
            }
        }
    }
}
