//! The broadband bed: noise that gets weaker towards the top, like a distant waterfall.

use std::{array, f32::consts::TAU};

use serde::{Deserialize, Serialize};

use super::{Definition, Drift, Instrument, Profile, held_note::HeldNote};
use crate::{
    audio::{SAMPLE_RATE, StereoMut},
    dsp::{spread, white},
    element::Element,
    event::{Note, NoteId},
    music::Music,
};

pub(super) const BROWN: Definition = Definition {
    element: Element::Noise,
    profile: Profile {
        level: 0.987,
        attack: 4.0,
        release: 5.0,
        cutoff: 6000.0,
        // The noise falls by 4 to 4.5 dB per octave, about halfway between pink and brown.
        slope: 0.85,
        width: 1.0,
        ..Profile::PLAIN
    },
    drift: Drift {
        slope: 0.2,
        ..Drift::NONE
    },
    effects: &[],
};

/// Corner frequencies of the low-pass stages whose sum is the noise. They run side by side.
const CORNERS: [f32; 6] = [50.0, 150.0, 450.0, 1350.0, 4050.0, 12_150.0];

/// The slope tilts the noise around this frequency, so that another color is as loud.
const PIVOT: f32 = 290.0;

/// Level of the noise at [`PIVOT`].
const LEVEL: f32 = 0.224_4;

/// Below about this frequency both sides are the same, as they are for any distant sound.
const COMMON: f32 = 250.0;

/// Rumble below this frequency would only use up level.
const RUMBLE: f32 = 30.0;

/// Picks the noise that [`white`] returns.
const SOURCE: u8 = 1;

/// The instrument. It ignores the partials of the profile.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Noise {
    note: HeldNote,
    /// Gain at the last sample rendered.
    gain: f32,
    /// The stages, for what both sides share and for what sets them apart.
    stages: [[f32; CORNERS.len()]; 2],
    /// The rumble that is taken out of each side.
    rumble: [f32; 2],
}

/// Share of the remaining distance that a low-pass stage covers per sample.
pub(super) fn step(corner: f32) -> f32 {
    1.0 - (-TAU * corner / SAMPLE_RATE as f32).exp()
}

impl Instrument for Noise {
    fn note_on(&mut self, note: Note, profile: &Profile, _music: &Music) {
        self.note.start(note, profile);
    }

    fn note_off(&mut self, id: NoteId) {
        self.note.release(id);
    }

    fn render(&mut self, profile: &Profile, music: &Music, out: StereoMut<'_>) {
        if self.is_silent() {
            return;
        }
        let target = self.note.advance(profile, out.left.len());
        let gain_step = (target - self.gain) / out.left.len() as f32;
        let filter = profile.filter(0.0);
        let steps = CORNERS.map(step);
        let rumble_step = step(RUMBLE);
        let gains = CORNERS
            .map(|corner| LEVEL * (corner / PIVOT).powf(-profile.slope) * filter.gain(corner));
        let shares = CORNERS.map(|corner| {
            let [near, far] = spread(profile.width * corner / (corner + COMMON));
            // As the sum and the difference of the two sides.
            [near + far, near - far].map(|share| share * std::f32::consts::FRAC_1_SQRT_2)
        });
        let gains: [[f32; CORNERS.len()]; 2] =
            array::from_fn(|part| array::from_fn(|stage| gains[stage] * shares[stage][part]));

        for (index, (left, right)) in out.left.iter_mut().zip(out.right).enumerate() {
            let input = white(SOURCE, music.transport.time().0 + index as u64);
            let mut parts = [0.0; 2];
            for (part, input) in input.into_iter().enumerate() {
                for stage in 0..CORNERS.len() {
                    let value = &mut self.stages[part][stage];
                    *value += (input - *value) * steps[stage];
                    parts[part] += *value * gains[part][stage];
                }
            }
            self.gain += gain_step;
            let sides = [parts[0] + parts[1], parts[0] - parts[1]];
            for ((side, rumble), out) in sides.iter().zip(&mut self.rumble).zip([left, right]) {
                *rumble += (side - *rumble) * rumble_step;
                *out += (side - *rumble) * self.gain;
            }
        }
        self.gain = target;
    }

    fn is_silent(&self) -> bool {
        self.note.is_silent()
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        instruments::{InstrumentId, testing::Player},
        test_sound::Recording,
    };

    fn play(brightness: f32) -> Recording {
        let mut player = Player::new(InstrumentId::Brown);
        player.profile.brightness = brightness;
        player.press(60);
        player.play(8.0);
        player.play(8.0)
    }

    /// Level around a frequency in decibels, averaged over a third of an octave.
    fn level(heard: &Recording, hertz: f64) -> f64 {
        let power: f64 = (-20..=20)
            .map(|step| heard.amplitude(hertz * (f64::from(step) / 120.0).exp2()))
            .map(|amplitude| f64::from(amplitude).powi(2))
            .sum();
        10.0 * power.log10()
    }

    #[test]
    fn falls_between_pink_and_brown_whatever_the_brightness() {
        let slopes = [0.0, 0.5, 1.0].map(|brightness| {
            let heard = play(brightness);
            (level(&heard, 125.0) - level(&heard, 8000.0)) / 6.0
        });
        assert!((3.5..5.5).contains(&slopes[1]), "{slopes:?}");
        assert!(slopes[0] > slopes[1] && slopes[1] > slopes[2], "{slopes:?}");
        // Little, because a darker bed would hide less of the room.
        assert!(slopes[0] - slopes[2] < 1.0, "{slopes:?}");
    }

    #[test]
    fn sides_share_the_lows_but_not_the_highs() {
        let heard = play(0.5);
        let difference = Recording {
            left: heard
                .left
                .iter()
                .zip(&heard.right)
                .map(|(l, r)| l - r)
                .collect(),
            right: Vec::new(),
        };
        let apart = |hertz| level(&difference, hertz) - level(&heard, hertz);
        assert!(apart(60.0) < -6.0, "{}", apart(60.0));
        assert!(apart(6000.0) > -0.5, "{}", apart(6000.0));
    }
}
