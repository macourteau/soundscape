//! Between ticks of the music and samples of the core.

use soundscape_engine::{
    audio::{BLOCK, Rate, SAMPLE_RATE},
    time::SampleTime,
};
use tonemill::{Flicks, SampleRate};

/// Ticks in a second.
pub(crate) const SECOND: u64 = SAMPLE_RATE as u64;

/// Tonemill's units of time in a tick.
const TICK: u64 = Flicks::PER_SECOND / SAMPLE_RATE as u64;

/// The clock of a core, which begins at 0 wherever the music is.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Clock {
    /// The moment of the music at which it begins: the start of a block.
    begins: SampleTime,
    rate: Rate,
}

impl Clock {
    pub(crate) const fn new(begins: SampleTime, rate: Rate) -> Self {
        Self { begins, rate }
    }

    /// Samples per second of the sound.
    pub(crate) const fn rate(self) -> Rate {
        self.rate
    }

    /// The same for the core.
    pub(crate) fn sample_rate(self) -> SampleRate {
        SampleRate::new(self.rate.hertz()).expect("Tonemill has every rate that the engine has")
    }

    /// The sample on which something happens at a moment, which is the nearest one.
    pub(crate) fn sample(self, time: SampleTime) -> u64 {
        self.rate.sample(time) - self.rate.sample(self.begins)
    }

    /// The time for which to send something, so that it happens on that sample.
    pub(crate) fn time(self, time: SampleTime) -> Flicks {
        Flicks::from_sample(self.sample(time), self.sample_rate())
    }

    /// The exact time of a moment. It is what a chord says of the next one, and may lie between two
    /// samples. What was before the clock is at its beginning.
    pub(crate) fn exact(self, time: SampleTime) -> Flicks {
        Flicks::new(time.0.saturating_sub(self.begins.0).saturating_mul(TICK))
    }

    /// The moment at such a time.
    pub(crate) fn moment(self, time: Flicks) -> SampleTime {
        self.begins + time.get() / TICK
    }

    /// The tick that belongs to a sample: the nearest one in the same block. A block begins on its
    /// first sample to the tick, so what is computed block by block adds up at every rate.
    pub(crate) fn tick(self, sample: u64) -> SampleTime {
        let start = self.block_of(sample);
        if self.sample(start) == sample {
            return start;
        }
        let (rate, ticks) = (u64::from(self.rate.hertz()), u64::from(SAMPLE_RATE));
        let sample = sample + self.rate.sample(self.begins);
        let nearest = (sample * ticks + rate / 2) / rate;
        SampleTime(nearest.min(start.0 + BLOCK as u64 - 1))
    }

    /// The first sample of the block after the one that holds a sample.
    pub(crate) fn next_block(self, sample: u64) -> u64 {
        self.sample(self.block_of(sample) + BLOCK as u64)
    }

    /// The start of the block that holds a sample.
    fn block_of(self, sample: u64) -> SampleTime {
        let (rate, ticks) = (u64::from(self.rate.hertz()), u64::from(SAMPLE_RATE));
        let sample = sample + self.rate.sample(self.begins);
        let start = |block: u64| SampleTime(block * BLOCK as u64);
        // Rounded, a sample can belong to the block before or after.
        let near = sample * ticks / rate / BLOCK as u64;
        if self.rate.sample(start(near + 1)) <= sample {
            start(near + 1)
        } else if self.rate.sample(start(near)) > sample {
            start(near - 1)
        } else {
            start(near)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Clocks at rates that divide a block evenly and at others, from two moments of the music.
    fn clocks() -> impl Iterator<Item = Clock> {
        let hertz = [8_000, 11_111, 44_100, 48_000, 48_001, 88_200, 192_000];
        hertz.into_iter().flat_map(|hertz| {
            let rate = Rate::new(hertz).expect("a rate in the range");
            [0, 7_919 * BLOCK as u64].map(|begins| Clock::new(SampleTime(begins), rate))
        })
    }

    #[test]
    fn every_moment_is_sent_for_the_sample_that_the_engine_gives_it() {
        for clock in clocks() {
            for tick in 0..20_000 {
                let time = clock.begins + tick;
                let sample = clock.rate.sample(time) - clock.rate.sample(clock.begins);
                assert_eq!(clock.time(time).sample(clock.sample_rate()), sample);
                assert_eq!(clock.moment(clock.exact(time)), time);
            }
        }
    }

    #[test]
    fn blocks_begin_and_end_on_their_ticks() {
        for clock in clocks() {
            let mut sample = 0;
            for block in 0..2_000 {
                let start = clock.begins + block * BLOCK as u64;
                assert_eq!(clock.tick(sample), start, "{clock:?}");
                let next = clock.next_block(sample);
                assert_eq!((next - sample) as usize, clock.rate.block(start));
                for inside in sample + 1..next {
                    let tick = clock.tick(inside);
                    assert!((start..start + BLOCK as u64).contains(&tick), "{clock:?}");
                    assert_eq!(clock.next_block(inside), next, "{clock:?}");
                    // Noise goes on from the sample that this tick stands for.
                    if clock.rate.hertz() <= SAMPLE_RATE {
                        assert_eq!(clock.sample(tick), inside, "{clock:?}");
                    }
                }
                sample = next;
            }
        }
    }
}
