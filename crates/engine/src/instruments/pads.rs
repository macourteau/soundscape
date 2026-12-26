//! Instruments for wide, slow chords.

use super::{Definition, Drift, Partial, Profile, Unison, harmonics, profile::sawtooth};
use crate::element::Element;

/// How pads drift.
const DRIFT: Drift = Drift {
    attack: 0.3,
    release: 0.3,
    cutoff: 0.35,
    motion: 0.15,
    motion_time: 0.4,
    ..Drift::NONE
};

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
        width: 0.9,
        reverb_send: 0.5,
        ..Profile::PLAIN
    },
    drift: DRIFT,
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
            Partial::steady(6.0, 0.0),
            Partial::steady(7.0, 0.0),
            Partial::steady(8.0, 0.1),
            Partial::steady(8.93, 0.03),
            Partial::steady(10.0, 0.05),
            Partial::steady(11.0, 0.0),
            Partial::steady(12.0, 0.0),
            Partial::steady(13.0, 0.0),
            Partial::steady(14.0, 0.0),
            Partial::steady(15.0, 0.0),
            Partial::steady(16.0, 0.0),
        ],
        detune: 0.3,
        cutoff: 1500.0,
        motion: 0.55,
        motion_time: 18.0,
        width: 1.0,
        reverb_send: 0.6,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// An old string machine: thin below, silky above and wide.
///
/// Its harmonics are so strong that some would flutter against those of other notes in the chord: the
/// fifth one against the second one of the note a tenth above, the ninth one against the fourth one
/// of the note a ninth above, and the fourth, eighth and twelfth ones within a fourth or a fifth.
/// These are weak or nearly missing, and the pairs sway slowly for the same reason.
///
/// At a low volume the ear counts the middle for more than a meter does. The second and third
/// harmonics are therefore well below the first one, or the strings would stand out of the mix, and
/// by the meter they are about a decibel below the other pads.
pub(super) const SOFT_STRINGS: Definition = Definition {
    element: Element::Pads,
    profile: Profile {
        level: 0.041,
        attack: 2.5,
        release: 5.0,
        partials: harmonics(&[
            1.0, 0.6, 0.4, 0.2, 0.06, 0.25, 0.25, 0.05, 0.02, 0.14, 0.14, 0.02, 0.1, 0.08,
        ]),
        detune: 0.3,
        unison: Unison::opening_in(10.0),
        cutoff: 1500.0,
        motion: 0.4,
        motion_time: 11.0,
        width: 1.0,
        reverb_send: 0.5,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// Flutes with a trace of breath around their tone. More of it would sound like wind in a microphone,
/// and make the tones waver. The upper harmonics carry some of it upwards, because around the first
/// one alone it is more of a rumble.
pub(super) const BREATH_FLUTES: Definition = Definition {
    element: Element::Pads,
    profile: Profile {
        level: 0.0546,
        attack: 3.0,
        release: 5.0,
        partials: harmonics(&[1.0, 0.35, 0.28, 0.25]),
        detune: 0.25,
        air: 0.1,
        cutoff: 900.0,
        motion: 0.4,
        motion_time: 16.0,
        width: 0.9,
        reverb_send: 0.55,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// Clarinets from afar, which have hardly any even harmonics. The fifth one is faint, because it would
/// flutter against the third one of the note a sixth above.
pub(super) const HOLLOW_WOOD: Definition = Definition {
    element: Element::Pads,
    profile: Profile {
        level: 0.0525,
        attack: 3.0,
        release: 6.0,
        partials: harmonics(&[1.0, 0.0, 0.6, 0.0, 0.06, 0.0, 0.22, 0.0, 0.12, 0.0, 0.06]),
        detune: 0.3,
        cutoff: 1050.0,
        motion: 0.4,
        motion_time: 20.0,
        width: 0.8,
        reverb_send: 0.5,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// A pulse wave whose width drifts. The harmonics of every note come and go one after the other.
pub(super) const DRIFTING_PULSE: Definition = Definition {
    element: Element::Pads,
    profile: Profile {
        level: 0.0445,
        attack: 3.0,
        release: 6.0,
        partials: harmonics(&sawtooth()),
        detune: 0.35,
        narrowing: 1.0,
        evenness: 1.0,
        cutoff: 1350.0,
        motion: 0.2,
        motion_time: 20.0,
        width: 0.9,
        reverb_send: 0.45,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// Horns from afar, whose sound opens slowly. The second harmonic carries it, and nothing lies above
/// the sixth. A stronger third would beat with the second of the note a fifth higher.
///
/// The second and what is above it lie where the ear is keen at a low volume. The first is therefore
/// nearly as strong, and by the meter the horns are about a decibel below most pads, like the strings.
pub(super) const DISTANT_HORNS: Definition = Definition {
    element: Element::Pads,
    profile: Profile {
        level: 0.0351,
        attack: 3.0,
        release: 5.0,
        partials: harmonics(&[0.8, 1.0, 0.4, 0.35, 0.2, 0.07]),
        detune: 0.2,
        cutoff: 1000.0,
        resonance: 0.8,
        sweep: -2.0,
        sweep_time: 6.0,
        motion: 0.25,
        motion_time: 26.0,
        width: 0.6,
        reverb_send: 0.65,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instruments::{InstrumentId, InstrumentSet, testing::Player};

    #[test]
    fn pads_are_equally_loud_at_a_low_volume_too() {
        // By a meter that counts the lows for more, they are by the test of all held notes.
        let levels: Vec<_> = InstrumentSet::all_for(Element::Pads)
            .iter()
            .map(|id| {
                let mut player = Player::new(id);
                for pitch in [53, 57, 60, 64] {
                    player.press(pitch);
                }
                player.play(player.profile.attack * 2.5);
                (id, player.play(60.0).a_weighted())
            })
            .collect();
        let mean = levels.iter().map(|(_, level)| level).sum::<f32>() / levels.len() as f32;
        println!("{levels:.1?}, mean {mean:.1}");
        assert!(
            levels.iter().all(|(_, level)| (level - mean).abs() < 1.0),
            "{levels:.1?}"
        );
    }

    #[test]
    fn breath_of_the_flutes_does_not_make_their_tones_waver() {
        for pitch in [55, 60, 69] {
            let mut player = Player::new(InstrumentId::BreathFlutes);
            player.press(pitch);
            player.play(8.0);
            let heard = player.play(60.0);
            let hertz = player.music.frequency(crate::harmony::Pitch(pitch));
            let waver = [1.0, 2.0, 3.0].map(|partial| heard.waver(partial * hertz));
            println!("{pitch}: {waver:.3?}");
            // The ear begins to notice at 3 to 4%.
            assert!(
                waver.iter().all(|&depth| depth < 0.03),
                "{pitch}: {waver:?}"
            );
        }
    }
}
