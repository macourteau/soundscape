use std::{fmt, time::Duration};

use soundscape_engine::audio::{BLOCK, SAMPLE_RATE};

/// Blocks in one second of audio.
const SECOND: u32 = SAMPLE_RATE / BLOCK as u32;

/// How fast blocks were rendered, compared with how long they play.
#[derive(Debug, Default)]
pub(crate) struct Speed {
    total: Duration,
    blocks: u32,
    /// Time spent so far on the current second of audio.
    second: Duration,
    /// Time spent on the slowest whole second of audio.
    slowest: Duration,
}

impl Speed {
    /// Counts one block and the time it took.
    pub(crate) fn add(&mut self, spent: Duration) {
        self.total += spent;
        self.second += spent;
        self.blocks += 1;
        if self.blocks.is_multiple_of(SECOND) {
            self.slowest = self.slowest.max(self.second);
            self.second = Duration::ZERO;
        }
    }
}

impl fmt::Display for Speed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let audio = f64::from(self.blocks) / f64::from(SECOND);
        let overall = audio / self.total.as_secs_f64();
        write!(f, "{overall:.1} times faster than real time")?;
        if self.blocks >= SECOND {
            let slowest = 1.0 / self.slowest.as_secs_f64();
            write!(f, ", {slowest:.1} times in the slowest second")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speed(blocks: &[(u32, u64)]) -> String {
        let mut speed = Speed::default();
        for &(count, micros) in blocks {
            for _ in 0..count {
                speed.add(Duration::from_micros(micros));
            }
        }
        speed.to_string()
    }

    #[test]
    fn compares_the_whole_and_the_slowest_second_with_real_time() {
        // A second of audio takes 37.5 ms, then 75 ms, then 37.5 ms.
        let whole = speed(&[(SECOND, 100), (SECOND, 200), (SECOND, 100)]);
        let expected = "20.0 times faster than real time, 13.3 times in the slowest second";
        assert_eq!(whole, expected);
    }

    #[test]
    fn less_than_a_second_has_no_slowest_second() {
        assert_eq!(
            speed(&[(SECOND - 1, 100)]),
            "26.7 times faster than real time"
        );
    }
}
