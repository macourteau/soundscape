//! Muted percussion: kits of three drums, all dark and soft.
//!
//! The thud and the tap are struck, and tuned to the root of the chord so that they blend with the
//! bass. The brush is a swell of noise. Each stroke fades by itself, so its release changes
//! nothing.

use serde::{Deserialize, Serialize};

use super::{
    Definition, Drift, Instrument, PARTIALS, Partial, Profile, held_note::HeldNote, noise::step,
    struck::Struck,
};
use crate::{
    audio::StereoMut,
    dsp::{spread, white},
    element::Element,
    event::{Note, NoteId},
    harmony::Pitch,
    music::Music,
};

/// Felt mallets on a large drum, with muted wood for the tap.
pub(super) const FELT_DRUMS: Definition = Definition {
    element: Element::Percussion,
    profile: Profile {
        level: 0.26,
        attack: 0.014,
        // Of the brush: how long it swells, and how long it then takes to fade.
        decay: 0.4,
        release: 0.9,
        partials: kit(
            &[
                (1.0, 1.0, 13.0),
                (1.59, 0.4, 20.0),
                (2.14, 0.3, 26.0),
                (2.92, 0.15, 34.0),
            ],
            &[(1.0, 0.8, 26.0), (2.76, 0.45, 45.0), (5.4, 0.2, 70.0)],
        ),
        cutoff: 700.0,
        width: 0.5,
        reverb_send: 0.3,
        echo_send: 0.1,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// Fingers on a small drum: the heel of the hand for the thud, the edge of the skin for the tap.
pub(super) const HAND_DRUMS: Definition = Definition {
    element: Element::Percussion,
    profile: Profile {
        level: 0.29,
        attack: 0.01,
        decay: 0.25,
        release: 0.6,
        partials: kit(
            &[
                (1.0, 0.7, 18.0),
                (2.0, 0.6, 20.0),
                (3.18, 0.25, 30.0),
                (4.28, 0.12, 40.0),
            ],
            &[
                (1.0, 0.7, 34.0),
                (1.59, 0.5, 40.0),
                (2.3, 0.35, 46.0),
                (3.6, 0.2, 55.0),
            ],
        ),
        cutoff: 900.0,
        width: 0.4,
        reverb_send: 0.35,
        echo_send: 0.15,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

const DRIFT: Drift = Drift {
    attack: 0.4,
    release: 0.4,
    cutoff: 0.4,
    ..Drift::NONE
};

/// How many partials of the profile describe the thud. The others are for the tap.
const OF_THE_THUD: usize = PARTIALS / 2;

/// The thud is tuned within the octave above this pitch: A1, 55 Hz.
const LOWEST_THUD: Pitch = Pitch(33);

/// The same for the tap: D4, 294 Hz.
const LOWEST_TAP: Pitch = Pitch(62);

/// The partials of both struck drums, from their ratio, level and damping.
const fn kit(thud: &[(f32, f32, f32)], tap: &[(f32, f32, f32)]) -> [Partial; PARTIALS] {
    assert!(thud.len() <= OF_THE_THUD && tap.len() <= PARTIALS - OF_THE_THUD);
    let mut partials = super::struck::ringing(thud);
    let tap = super::struck::ringing(tap);
    let mut index = OF_THE_THUD;
    while index < PARTIALS {
        partials[index] = tap[index - OF_THE_THUD];
        index += 1;
    }
    partials
}

/// One drum of a kit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) enum Drum {
    /// Low and round.
    Thud,
    /// Short and higher.
    Tap,
    /// A swell of noise.
    Brush,
}

impl Drum {
    /// The note that plays the drum: the key of the most similar sound in General MIDI, so that a
    /// MIDI file makes sense in other programs.
    pub(crate) const fn pitch(self) -> Pitch {
        Pitch(match self {
            // Bass drum.
            Self::Thud => 36,
            // Side stick.
            Self::Tap => 37,
            // Cabasa.
            Self::Brush => 69,
        })
    }

    /// The drum that a note plays. A note that is not in the kit plays the nearest one.
    const fn of(pitch: Pitch) -> Self {
        match pitch.0 {
            0..=36 => Self::Thud,
            37..=52 => Self::Tap,
            _ => Self::Brush,
        }
    }
}

/// The instrument.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Drums {
    struck: Struck,
    brush: Brush,
}

impl Instrument for Drums {
    fn note_on(&mut self, note: Note, profile: &Profile, music: &Music) {
        let (lowest, partials) = match Drum::of(note.pitch) {
            Drum::Thud => (LOWEST_THUD, &profile.partials[..OF_THE_THUD]),
            Drum::Tap => (LOWEST_TAP, &profile.partials[OF_THE_THUD..]),
            Drum::Brush => return self.brush.start(note, profile),
        };
        let mut drum = Profile {
            partials: [Partial::NONE; PARTIALS],
            // A drum stays in its place whatever note it is tuned to.
            width: 0.0,
            ..*profile
        };
        drum.partials[..partials.len()].copy_from_slice(partials);
        let pitch = music.harmony.chord.root.at_or_above(lowest);
        self.struck.note_on(Note { pitch, ..note }, &drum, music);
    }

    fn note_off(&mut self, _id: NoteId) {}

    fn render(&mut self, profile: &Profile, music: &Music, mut out: StereoMut<'_>) {
        self.brush.render(profile, music, &mut out);
        self.struck.render(profile, music, out);
    }

    fn is_silent(&self) -> bool {
        self.struck.is_silent() && self.brush.note.is_silent()
    }
}

/// Level of the brush next to the struck drums.
const BRUSHED: f32 = 3.4;

/// The more the filter lets through, the louder the noise. Its level makes up for that with this
/// power of the distance from this cutoff.
const EVEN_FROM: f32 = 700.0;
const EVENED: f32 = 0.8;

/// The brush leaves the range below this frequency to the thud.
const BRUSH_FROM: f32 = 280.0;

/// The brush never hisses, however bright the listener wants it.
const BRUSH_UP_TO: f32 = 1600.0;

/// Picks the noise that [`white`] returns.
const SOURCE: u8 = 3;

/// A stroke of the brush. Another one goes on from its level.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Brush {
    note: HeldNote,
    /// Gain at the last sample rendered.
    gain: f32,
    /// Low-pass stages, one after the other, for each side.
    stages: [[f32; 4]; 2],
    /// What is below [`BRUSH_FROM`] on each side, which is taken out.
    lows: [f32; 2],
}

impl Brush {
    fn start(&mut self, note: Note, profile: &Profile) {
        let swell = Profile {
            attack: profile.decay,
            decay: profile.release,
            sustain: 0.0,
            ..*profile
        };
        self.note.start(note, &swell);
    }

    fn render(&mut self, profile: &Profile, music: &Music, out: &mut StereoMut<'_>) {
        if self.note.is_silent() {
            return;
        }
        let cutoff = profile.open_cutoff(0.0).min(BRUSH_UP_TO);
        let level = BRUSHED * (EVEN_FROM / cutoff).powf(EVENED);
        let target = self.note.advance(out.left.len()) * level;
        let gain_step = (target - self.gain) / out.left.len() as f32;
        let darken = step(cutoff);
        let thin = step(BRUSH_FROM);
        let [near, far] = spread(profile.width);
        let samples = out.left.iter_mut().zip(out.right.iter_mut());
        for (index, (left, right)) in samples.enumerate() {
            let [a, b] = white(SOURCE, music.transport.time().0 + index as u64);
            self.gain += gain_step;
            let sides = [near * a + far * b, near * b + far * a];
            for (side, (input, out)) in sides.into_iter().zip([left, right]).enumerate() {
                let mut sample = input;
                for stage in &mut self.stages[side] {
                    *stage += (sample - *stage) * darken;
                    sample = *stage;
                }
                let low = &mut self.lows[side];
                *low += (sample - *low) * thin;
                *out += (sample - *low) * self.gain;
            }
        }
        self.gain = target;
        if self.note.is_silent() {
            *self = Self::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Drum::*, *};
    use crate::{
        audio::SAMPLE_RATE,
        harmony::{Chord, PitchClass},
        instruments::{InstrumentId, testing::Player},
        test_sound::{Recording, spectrum},
    };

    const KITS: [InstrumentId; 2] = [InstrumentId::FeltDrums, InstrumentId::HandDrums];
    const DRUMS: [Drum; 3] = [Thud, Tap, Brush];

    fn player(id: InstrumentId, root: PitchClass) -> Player {
        let mut player = Player::new(id);
        let chord = Chord::new(root, &[3, 7, 10]);
        (player.music.harmony.chord, player.music.harmony.next) = (chord, chord);
        player
    }

    /// Two seconds from the start of one stroke.
    fn stroke(id: InstrumentId, drum: Drum, brightness: f32) -> Recording {
        let mut player = player(id, PitchClass::D);
        player.profile.brightness = brightness;
        player.strike(drum.pitch().0, 100);
        player.play(2.0)
    }

    fn decibels(power: f64) -> f64 {
        10.0 * power.log10()
    }

    /// Every combination of kit, drum and brightness.
    fn all() -> impl Iterator<Item = (InstrumentId, Drum, f32)> {
        let drums = KITS.into_iter().flat_map(|id| DRUMS.map(|drum| (id, drum)));
        drums.flat_map(|(id, drum)| [0.0, 0.5, 1.0].map(|brightness| (id, drum, brightness)))
    }

    #[test]
    fn no_drum_is_crisp_and_the_thud_is_lowest() {
        const LENGTH: usize = 1 << 16;
        const START: usize = LENGTH / 2 - 4800;
        for (id, drum, brightness) in all() {
            // The stroke is in the middle, where the window of the spectrum is open.
            let mut sound = vec![0.0; START];
            sound.extend(&stroke(id, drum, brightness).left[..LENGTH - START]);
            let power = spectrum(&sound);
            let above = |hertz: usize| {
                let first = hertz * LENGTH / SAMPLE_RATE as usize;
                let all = power.iter().sum::<f64>();
                decibels(power[first..].iter().sum::<f64>() / all)
            };
            let case = format!("{id:?} {drum:?} at {brightness}");
            assert!(above(4000) < -30.0, "{case}: {} dB", above(4000));
            assert_eq!(above(200) > -10.0, drum != Thud, "{case}");
        }
    }

    #[test]
    fn drums_are_in_balance_at_any_brightness() {
        for (id, drum, brightness) in all() {
            let loudness = stroke(id, drum, brightness).between(0.0, 1.0).loudness();
            println!("{id:?} {drum:?} at {brightness}: {loudness:.1}");
            assert!(
                (-37.0..-28.0).contains(&loudness),
                "{id:?} {drum:?}: {loudness}"
            );
        }
    }

    #[test]
    fn strokes_begin_softly_and_fade_by_themselves() {
        for (id, drum, _) in all() {
            let mut player = player(id, PitchClass::D);
            assert!(player.is_silent());
            player.strike(drum.pitch().0, 127);
            let start = player.play(0.003).peak();
            let mut released = player.clone();
            released.release(drum.pitch().0);
            let heard = player.play(1.0);
            assert!(start < heard.peak() * 0.2, "{id:?} {drum:?}");
            let swells = heard.between(0.0, 0.1).peak() < heard.peak() * 0.6;
            assert_eq!(swells, drum == Brush, "{id:?} {drum:?}");
            assert_eq!(released.play(1.0), heard, "a release changes nothing");
            player.play(4.0);
            assert!(player.is_silent(), "{id:?} {drum:?}");
            assert!(player.play(0.1).peak() <= 0.0);
        }
    }

    #[test]
    fn struck_drums_follow_the_chord_from_the_middle() {
        for id in KITS {
            for (drum, d, g) in [(Thud, 73.42, 98.0), (Tap, 293.66, 392.0)] {
                for (root, expected, other) in [(PitchClass::D, d, g), (PitchClass::D.up(5), g, d)]
                {
                    let mut player = player(id, root);
                    player.strike(drum.pitch().0, 100);
                    let heard = player.play(0.5);
                    let [expected, other] = [expected, other].map(|hertz| heard.amplitude(hertz));
                    assert!(expected > other * 1.5, "{id:?} {drum:?}");
                    let apart = heard
                        .left
                        .iter()
                        .zip(&heard.right)
                        .map(|(l, r)| (l - r).abs());
                    // Only the companions of the partials differ.
                    assert!(
                        apart.fold(0.0, f32::max) < heard.peak() * 0.4,
                        "{id:?} {drum:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn next_stroke_of_the_brush_goes_on_without_a_click() {
        for id in KITS {
            let mut player = player(id, PitchClass::D);
            player.strike(Brush.pitch().0, 100);
            let usual = player.play(0.3).steepest();
            for _ in 0..8 {
                player.strike(Brush.pitch().0, 100);
                let next = player.play(0.1).steepest();
                assert!(next < usual * 1.8, "{id:?}: {usual} {next}");
            }
        }
    }

    #[test]
    fn any_note_plays_the_nearest_drum() {
        for drum in DRUMS {
            assert_eq!(Drum::of(drum.pitch()), drum);
        }
        let played = [0, 35, 38, 45, 60, 127].map(|pitch| Drum::of(Pitch(pitch)));
        assert_eq!(played, [Thud, Thud, Tap, Tap, Brush, Brush]);
    }
}
