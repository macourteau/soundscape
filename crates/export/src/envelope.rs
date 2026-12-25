use soundscape_engine::audio::SAMPLE_RATE;

/// Ticks in the fades of audio that begins or ends in the middle of the music.
pub(crate) const FADE: u64 = 2 * SAMPLE_RATE as u64;

/// The fades at the ends of audio files, counted in samples.
pub(crate) struct Envelope {
    start: u64,
    /// Samples that the fade at the start lasts, or 0 for none.
    fade_in: u64,
    fade_out: u64,
    /// When the fade at the end reaches silence, at the latest possible end of the files.
    pub(crate) end: u64,
}

impl Envelope {
    pub(crate) const fn new(start: u64, fade_in: u64, fade_out: u64, end: u64) -> Self {
        Self {
            start,
            fade_in,
            fade_out,
            end,
        }
    }

    /// The gains from one sample on.
    pub(crate) fn gains(&self, first: u64) -> impl Iterator<Item = f32> {
        (first..).map(|sample| self.gain(sample))
    }

    /// The gain of one sample.
    fn gain(&self, sample: u64) -> f32 {
        let last = self.end - (sample + 1);
        rise(sample - self.start, self.fade_in) * rise(last, self.fade_out)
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
        let envelope = Envelope::new(100, 10, 20, 200);
        let gains: Vec<_> = (100..200).map(|t| envelope.gain(t)).collect();
        assert!(gains[0] <= 0.0 && gains[99] <= 0.0);
        assert!(gains[..=10].is_sorted());
        assert!(gains[10..80].iter().all(|&gain| gain >= 1.0));
        assert!(gains[79..].iter().rev().is_sorted());
        assert!((gains[5] - 0.5).abs() < 1e-6 && (gains[89] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn envelope_without_a_fade_starts_at_once() {
        let envelope = Envelope::new(100, 0, 20, 200);
        assert!(envelope.gain(100) >= 1.0);
    }
}
