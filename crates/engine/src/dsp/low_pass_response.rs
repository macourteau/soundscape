/// How a resonant low-pass filter with a slope of 12 dB per octave weakens a steady tone.
///
/// For sounds made of sines: a gain for each partial takes the place of a filter in the signal
/// path. It has no state, does not ring, and costs one square root and one division per partial.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LowPassResponse {
    cutoff: f32,
    resonance: f32,
}

impl LowPassResponse {
    /// `resonance` is the gain at the cutoff frequency. At 0.7 there is no peak.
    pub(crate) const fn new(cutoff: f32, resonance: f32) -> Self {
        Self { cutoff, resonance }
    }

    /// The gain at a frequency.
    pub(crate) fn gain(self, hertz: f32) -> f32 {
        let ratio = hertz / self.cutoff;
        let squared = ratio * ratio;
        let peak = squared / (self.resonance * self.resonance);
        1.0 / ((1.0 - squared) * (1.0 - squared) + peak).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weakens_what_lies_above_the_cutoff() {
        let filter = LowPassResponse::new(1000.0, 2.0);
        assert!((filter.gain(10.0) - 1.0).abs() < 1e-3);
        assert!((filter.gain(1000.0) - 2.0).abs() < 1e-3);
        let octave = filter.gain(8000.0) / filter.gain(16_000.0);
        assert!((octave - 4.0).abs() < 0.1, "{octave}");
    }
}
