//! Instruments for wide, slow chords.

use super::{Definition, PARTIALS, Partial, Profile, harmonics};
use crate::element::Element;

/// A dark sawtooth that opens as it swells.
pub(super) const WARM_ANALOGUE: Definition = Definition {
    element: Element::Pads,
    profile: Profile {
        level: 0.0574,
        attack: 3.5,
        release: 7.0,
        partials: harmonics(&sawtooth()),
        detune: 0.45,
        cutoff: 650.0,
        sweep: -1.0,
        sweep_time: 7.0,
        motion: 0.5,
        motion_time: 22.0,
        tide: 0.25,
        width: 0.9,
        reverb_send: 0.5,
        echo_send: 0.1,
        ..Profile::PLAIN
    },
    effects: &[],
};

/// Sparse partials like those of metal bars. The faint ones between the harmonics tell it from an
/// organ.
pub(super) const BOWED_METAL: Definition = Definition {
    element: Element::Pads,
    profile: Profile {
        level: 0.0606,
        attack: 5.0,
        release: 9.0,
        partials: [
            Partial::steady(1.0, 1.0),
            Partial::steady(2.0, 0.22),
            Partial::steady(3.0, 0.1),
            Partial::steady(4.0, 0.42),
            Partial::steady(5.4, 0.05),
            Partial::steady(8.0, 0.1),
            Partial::steady(8.93, 0.03),
            Partial::steady(10.0, 0.05),
            Partial::NONE,
            Partial::NONE,
            Partial::NONE,
            Partial::NONE,
            Partial::NONE,
            Partial::NONE,
            Partial::NONE,
            Partial::NONE,
        ],
        detune: 0.3,
        cutoff: 1500.0,
        motion: 0.55,
        motion_time: 18.0,
        tide: 0.25,
        width: 1.0,
        reverb_send: 0.6,
        echo_send: 0.15,
        ..Profile::PLAIN
    },
    effects: &[],
};

/// Levels of the harmonics of a sawtooth.
const fn sawtooth() -> [f32; PARTIALS] {
    let mut levels = [0.0; PARTIALS];
    let mut index = 0;
    while index < PARTIALS {
        levels[index] = 1.0 / (index + 1) as f32;
        index += 1;
    }
    levels
}

#[cfg(test)]
mod tests {
    use crate::{
        Transport,
        instruments::{InstrumentId, testing::Player},
        test_sound::{Recording, level_at},
        time::Tempo,
    };

    /// Four bars of a held chord, once every note is at its level.
    fn four_bars(id: InstrumentId, tempo: Tempo, tide: f32) -> Recording {
        let mut player = Player::new(id);
        player.profile.tide = tide;
        player.music.transport = Transport::start(tempo);
        for pitch in [53, 57, 60, 64] {
            player.press(pitch);
        }
        let bar = 4.0 * 60_000.0 / tempo.milli_bpm() as f32;
        player.play(8.0 * bar);
        player.play(4.0 * bar)
    }

    #[test]
    fn pads_open_and_close_gently_every_two_bars() {
        for id in [InstrumentId::WarmAnalogue, InstrumentId::BowedMetal] {
            for tempo in [Tempo::from_bpm(60), Tempo::MAX] {
                let tide = id.definition().profile.tide;
                let [moving, still] = [tide, 0.0].map(|tide| four_bars(id, tempo, tide));
                // How much the tide lifts something around a moment, in half bars.
                let half_bar = moving.left.len() / 8;
                let lift = |half: usize, level: fn(&[f32]) -> f64| {
                    let around = half * half_bar - half_bar / 4..half * half_bar + half_bar / 4;
                    level(&moving.left[around.clone()]) - level(&still.left[around])
                };
                let upper = |samples: &[f32]| level_at(samples, 4.0 * 329.63);
                let [open, between, closed] = [2, 3, 4].map(|half| lift(half, upper));
                assert!((0.5..3.0).contains(&open), "{id:?}: {open}");
                assert!(between.abs() < 0.3, "{id:?}: {between}");
                assert!((-3.0..-0.5).contains(&closed), "{id:?}: {closed}");
                assert!((lift(6, upper) - open).abs() < 0.3, "{id:?}");

                let power = |samples: &[f32]| {
                    let sum = samples.iter().map(|s| f64::from(s * s)).sum::<f64>();
                    10.0 * sum.log10()
                };
                for half in 1..8 {
                    let louder = lift(half, power);
                    assert!(louder.abs() < 0.5, "{id:?} pulses by {louder} dB");
                }
                assert!(moving.tremble() < still.tremble() + 0.002, "{id:?}");
            }
        }
    }
}
