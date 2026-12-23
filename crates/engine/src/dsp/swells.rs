use serde::{Deserialize, Serialize};

use crate::audio::SAMPLE_RATE;

/// Slow swells of many voices or partials, each at its own pace, that keep a held sound alive.
///
/// All of them follow from one position, so any number costs a few bytes. The paces differ by up
/// to a factor of two and have no common period.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct Swells {
    /// Swells of average length since the start.
    position: f64,
}

impl Swells {
    /// Moves on by some samples, during which a swell lasts about `seconds`.
    pub(crate) fn advance(&mut self, seconds: f32, samples: usize) {
        self.position += samples as f64 / (f64::from(seconds) * f64::from(SAMPLE_RATE));
    }

    /// The present gain of one member, from `1 - depth` to 1.
    pub(crate) fn gain(&self, member: usize, depth: f32) -> f32 {
        const GOLDEN: f64 = 0.618_033_988_749_895;
        let scattered = (member as f64 * GOLDEN).fract();
        let pace = 0.7 + 0.7 * scattered;
        let phase = (self.position * pace + scattered * 7.0).fract() as f32;
        let height = (2.0 * phase - 1.0).abs();
        let eased = height * height * (3.0 - 2.0 * height);
        1.0 - depth * eased
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_swell_slowly_and_independently() {
        let mut swells = Swells::default();
        let mut heard = [const { Vec::new() }; 2];
        for _ in 0..600 {
            swells.advance(20.0, SAMPLE_RATE as usize / 5);
            for (member, heard) in heard.iter_mut().enumerate() {
                heard.push(swells.gain(member, 0.6));
            }
        }
        for heard in &heard {
            let low = heard.iter().copied().fold(1.0, f32::min);
            let high = heard.iter().copied().fold(0.0, f32::max);
            assert!((0.4..0.42).contains(&low), "{low}");
            assert!((0.98..=1.0).contains(&high), "{high}");
            assert!(heard.windows(2).all(|w| (w[1] - w[0]).abs() < 0.03));
        }
        let apart = heard[0].iter().zip(&heard[1]).map(|(a, b)| (a - b).abs());
        assert!(apart.fold(0.0, f32::max) > 0.4);
    }
}
