use std::{fmt, ops::Add, str::FromStr};

use serde::Deserialize;
use soundscape_engine::audio::SAMPLE_RATE;

/// A time on the timeline or a length, in samples. Written as `1:02:03`, `2:03` or `3.5`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
pub(crate) struct Time(pub(crate) u64);

/// Times end here, so that no file or count can overflow.
const HOURS: u64 = 24;

/// A text is not a time.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("a time looks like 1:02:03, 2:03 or 3.5 (seconds) and is at most {HOURS} hours")]
pub(crate) struct NotATime;

impl Time {
    pub(crate) const fn minutes(count: u64) -> Self {
        Self(count * 60 * SAMPLE_RATE as u64)
    }
}

impl Add for Time {
    type Output = Self;

    fn add(self, length: Self) -> Self {
        Self(self.0 + length.0)
    }
}

impl FromStr for Time {
    type Err = NotATime;

    fn from_str(text: &str) -> Result<Self, NotATime> {
        let (whole, fraction) = text.split_once('.').unwrap_or((text, "0"));
        let parts: Vec<_> = whole.split(':').collect();
        // `parse` alone would also take signs and exponents.
        let is_number = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if parts.len() > 3 || !parts.iter().chain([&fraction]).all(|part| is_number(part)) {
            return Err(NotATime);
        }
        let mut seconds = 0;
        for (index, part) in parts.iter().enumerate() {
            let number: u32 = part.parse().map_err(|_| NotATime)?;
            if index > 0 && number >= 60 {
                return Err(NotATime);
            }
            seconds = seconds * 60 + u64::from(number);
        }
        let fraction: f64 = format!("0.{fraction}").parse().map_err(|_| NotATime)?;
        let rest = (fraction * f64::from(SAMPLE_RATE)).round() as u64;
        let samples = seconds * u64::from(SAMPLE_RATE) + rest;
        if samples <= HOURS * 3600 * u64::from(SAMPLE_RATE) {
            Ok(Self(samples))
        } else {
            Err(NotATime)
        }
    }
}

impl TryFrom<String> for Time {
    type Error = NotATime;

    fn try_from(text: String) -> Result<Self, NotATime> {
        text.parse()
    }
}

/// Shows whole seconds.
impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let seconds = self.0 / u64::from(SAMPLE_RATE);
        let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
        if hours > 0 {
            write!(f, "{hours}:{minutes:02}:{:02}", seconds % 60)
        } else {
            write!(f, "{minutes}:{:02}", seconds % 60)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_seconds_minutes_and_hours() {
        for (text, seconds) in [
            ("0", 0.0),
            ("90", 90.0),
            ("0.5", 0.5),
            ("2:03", 123.0),
            ("0.3333333333333", 1.0 / 3.0),
            ("90:00", 5400.0),
            ("1:02:03.25", 3723.25),
            ("24:00:00", 86_400.0),
        ] {
            let samples = (seconds * 48_000.0) as u64;
            assert_eq!(text.parse(), Ok(Time(samples)), "{text}");
        }
    }

    #[test]
    fn refuses_everything_else() {
        let texts = "|x|-1|+1|1:60|1:60:00|:30|1:|1:2:3:4|1e3|1.|.5|1.-5|24:00:01|99999999999";
        for text in texts.split('|') {
            assert_eq!(text.parse::<Time>(), Err(NotATime), "{text}");
        }
    }

    #[test]
    fn shows_hours_only_when_there_are_any() {
        let show = |seconds: u64| Time(seconds * 48_000 + 47_999).to_string();
        assert_eq!(show(5), "0:05");
        assert_eq!(show(3723), "1:02:03");
    }
}
