use std::array;

use soundscape_engine::{
    audio::{BLOCK, SAMPLE_RATE},
    time::SampleTime,
};

/// Length of the fades of audio that begins or ends in the middle of the music.
pub(crate) const FADE: u64 = 2 * SAMPLE_RATE as u64;

/// The fades at the ends of audio files.
pub(crate) struct Envelope {
    start: SampleTime,
    /// Samples that the fade at the start lasts, or 0 for none.
    fade_in: u64,
    fade_out: u64,
    /// When the fade at the end reaches silence, at the latest possible end of the files.
    pub(crate) end: SampleTime,
}

impl Envelope {
    pub(crate) const fn new(
        start: SampleTime,
        fade_in: u64,
        fade_out: u64,
        end: SampleTime,
    ) -> Self {
        Self {
            start,
            fade_in,
            fade_out,
            end,
        }
    }

    /// The gains of the samples of a block.
    pub(crate) fn gains(&self, start: SampleTime) -> [f32; BLOCK] {
        array::from_fn(|index| self.gain(start + index as u64))
    }

    /// The gain of one sample.
    fn gain(&self, time: SampleTime) -> f32 {
        let last = self.end - (time + 1);
        rise(time - self.start, self.fade_in) * rise(last, self.fade_out)
    }
}

/// A smooth rise from 0 to 1 over `length` samples.
pub(crate) fn rise(position: u64, length: u64) -> f32 {
    if position >= length {
        return 1.0;
    }
    let share = position as f32 / length as f32;
    share * share * (3.0 - 2.0 * share)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_is_silent_at_both_ends_and_full_between_the_fades() {
        let envelope = Envelope::new(SampleTime(100), 10, 20, SampleTime(200));
        let gains: Vec<_> = (100..200).map(|t| envelope.gain(SampleTime(t))).collect();
        assert!(gains[0] <= 0.0 && gains[99] <= 0.0);
        assert!(gains[..=10].is_sorted());
        assert!(gains[10..80].iter().all(|&gain| gain >= 1.0));
        assert!(gains[79..].iter().rev().is_sorted());
        assert!((gains[5] - 0.5).abs() < 1e-6 && (gains[89] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn envelope_without_a_fade_starts_at_once() {
        let envelope = Envelope::new(SampleTime(100), 0, 20, SampleTime(200));
        assert!(envelope.gain(SampleTime(100)) >= 1.0);
    }
}
