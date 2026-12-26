//! Bells: soft strikes that ring for many seconds and overlap.

use super::{Definition, Drift, Profile, Unison, struck::ringing};
use crate::element::Element;

/// How all bells drift.
const DRIFT: Drift = Drift {
    attack: 0.4,
    cutoff: 0.4,
    echo_send: 0.7,
    ..Drift::NONE
};

/// A struck glass bowl.
pub(super) const SMALL_GLASS: Definition = Definition {
    element: Element::Bells,
    profile: Profile {
        level: 0.19,
        attack: 0.018,
        partials: ringing(&[
            (1.0, 1.0, 0.46),
            (2.32, 0.45, 0.85),
            (4.25, 0.35, 1.6),
            (6.63, 0.18, 2.9),
            (9.38, 0.06, 4.4),
        ]),
        detune: 0.35,
        cutoff: 1400.0,
        width: 0.4,
        reverb_send: 0.6,
        echo_send: 0.45,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// A small cast bell.
pub(super) const BRONZE: Definition = Definition {
    element: Element::Bells,
    profile: Profile {
        level: 0.155,
        attack: 0.03,
        // The fourth one is the third of a church bell, which is always minor. Here it follows the
        // harmony.
        partials: ringing(&[
            (1.0, 1.0, 0.54),
            (2.0, 0.5, 0.93),
            (0.5, 0.5, 0.31),
            (1.2, 0.4, 0.64),
            (1.5, 0.2, 0.92),
            (2.97, 0.25, 1.7),
            (4.34, 0.15, 2.6),
            (5.86, 0.08, 3.6),
        ]),
        detune: 0.3,
        cutoff: 1100.0,
        width: 0.4,
        reverb_send: 0.55,
        echo_send: 0.35,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// A large metal bowl struck with a soft mallet: dark, long and swaying slowly. As in a real one, the
/// note lasts longest and the partials above it fade the sooner the higher they are. The hum an
/// octave below, which no real bowl has, belongs to the strike and is gone before the note.
pub(super) const SINGING_BOWL: Definition = Definition {
    element: Element::Bells,
    profile: Profile {
        level: 0.18,
        attack: 0.08,
        partials: ringing(&[
            (1.0, 1.0, 0.55),
            (2.77, 0.4, 0.85),
            (0.5, 0.14, 1.0),
            (5.18, 0.18, 1.9),
        ]),
        detune: 0.6,
        unison: Unison::opening_in(4.5),
        cutoff: 1800.0,
        width: 0.35,
        reverb_send: 0.5,
        echo_send: 0.3,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// A vibraphone with soft mallets, whose motor hardly turns. Its upper partial, two octaves above the
/// note, fades only a little sooner. Without it a bare sine would ring on. The low filter keeps that
/// partial out of high notes, where it would be piercing.
pub(super) const SOFT_VIBES: Definition = Definition {
    element: Element::Bells,
    profile: Profile {
        level: 0.2185,
        attack: 0.02,
        partials: ringing(&[(1.0, 1.0, 0.88), (4.0, 0.5, 1.3)]),
        detune: 0.45,
        cutoff: 900.0,
        width: 0.45,
        reverb_send: 0.5,
        echo_send: 0.45,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// A wet finger on the rim of a glass. It swells instead of striking.
pub(super) const RUBBED_GLASS: Definition = Definition {
    element: Element::Bells,
    profile: Profile {
        level: 0.2393,
        attack: 0.35,
        partials: ringing(&[(1.0, 1.0, 0.55), (2.0, 0.26, 0.8), (3.0, 0.16, 1.1)]),
        detune: 0.45,
        cutoff: 2000.0,
        width: 0.5,
        reverb_send: 0.65,
        echo_send: 0.35,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// A short, warm bar of wood, tuned like that of a xylophone. Unlike in metal, its upper partials are
/// gone almost at once.
pub(super) const ROSEWOOD: Definition = Definition {
    element: Element::Bells,
    profile: Profile {
        level: 0.246,
        attack: 0.012,
        partials: ringing(&[(1.0, 1.0, 1.8), (3.0, 0.42, 6.0), (6.2, 0.2, 13.0)]),
        detune: 0.3,
        cutoff: 2000.0,
        width: 0.45,
        reverb_send: 0.6,
        echo_send: 0.5,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

#[cfg(test)]
mod tests {
    use crate::{
        harmony::Pitch,
        instruments::{InstrumentId, testing::Player},
    };

    #[test]
    fn note_of_the_singing_bowl_outlasts_its_hum_and_fades_in_twelve_seconds() {
        let mut player = Player::new(InstrumentId::SingingBowl);
        player.press(69);
        let heard = player.play(13.1);
        let note = player.music.frequency(Pitch(69));
        let level = |hertz: f64, at: f32| {
            let part = heard.mono().between(at, at + 0.5);
            20.0 * part.amplitude(hertz).log10()
        };
        let [note, hum] = [note, note / 2.0]
            .map(|hertz| [2.5, 5.0, 12.5].map(|at| level(hertz, 0.1) - level(hertz, at)));
        println!("the note falls by {note:.0?} dB and the hum by {hum:.0?}");
        // The companions of unison come and go, which moves the note by about 2 dB.
        assert!((note[2] - 60.0).abs() < 5.0, "{note:?}");
        assert!(
            hum[0] > note[0] && hum[1] > note[1] + 5.0,
            "{note:?} {hum:?}"
        );
    }
}
