//! What the strings of all keys share: the soundboard with the case around it, and the other
//! strings of the piano, which sound along while the pedal is down.

use std::{array, f32::consts::PI};

use serde::{Deserialize, Serialize};

use super::{
    super::{Profile, noise::step},
    choice,
    strings::stretch,
};
use crate::{
    audio::{MOST, Rate, flush},
    dsp::{Place, PlacedSines},
    echo::ShortEcho,
    harmony::{Chord, Pitch},
    music::Music,
    time::Tempo,
};

/// Loss factor of a soundboard, which hardly depends on the frequency.
const LOSS: f32 = 0.023;

/// Hertz from one mode of a soundboard to the next, on average.
const SPACING: f32 = 22.0;

/// How easily the soundboard moves at a frequency, compared with its average.
///
/// Its modes lie so close that they overlap, more so towards the top, and each is stronger or
/// weaker where the strings meet the bridge. No two partials therefore fade alike, or are equally
/// loud. The modes are those of one imagined piano, always the same.
pub(super) fn mobility(hertz: f32) -> f32 {
    const NEAR: i32 = 6;
    let at = hertz / SPACING;
    let width = LOSS * hertz / (2.0 * SPACING);
    let nearest = at.round() as i32;
    let modes = (nearest - NEAR..=nearest + NEAR).filter(|&mode| mode > 1);
    let sum: f32 = modes
        .map(|mode| {
            let mode = mode as usize;
            let away = at - mode as f32 - 0.6 * (choice(0, mode, "mode") - 0.5);
            let strength = 0.3 + 1.4 * choice(0, mode, "strength");
            strength * width / (PI * (away * away + width * width))
        })
        .sum();
    // As they are, single keys would fade twice as fast as others.
    sum.powf(0.35)
}

/// The modes that a stroke is heard to excite by itself: hertz and level.
///
/// A mode can swing towards the listener first or away. If all of them went the same way, they would
/// add up to a click in the first moment, ahead of the note.
const MODES: [(f32, f32); 6 * PlacedSines::COUNT] = [
    (58.0, 0.3),
    (83.0, 0.7),
    (104.0, -0.6),
    (131.0, 0.9),
    (157.0, 0.7),
    (193.0, 1.0),
    (229.0, -0.8),
    (281.0, -1.0),
    (343.0, 0.9),
    (417.0, -1.0),
    (489.0, 0.8),
    (571.0, 1.0),
    (662.0, 0.9),
    (764.0, 0.8),
    (877.0, 1.0),
    (1009.0, -0.9),
    (1163.0, 1.0),
    (1327.0, 0.8),
    (1523.0, 1.0),
    (1747.0, 0.9),
    (2011.0, -1.0),
    (2339.0, 0.9),
    (2707.0, 1.0),
    (3163.0, 0.8),
];

/// The knock of hammer and key, which the soundboard and the case turn into a short, dull sound.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(super) struct Board {
    modes: [PlacedSines; MODES.len() / PlacedSines::COUNT],
    /// The push that is on its way to the modes, and the part of it that has arrived.
    push: f32,
    force: f32,
}

impl Board {
    /// Knocks at it.
    pub(super) fn knock(&mut self, level: f32, width: f32, rate: Rate) {
        if self.is_silent() {
            self.tune(width, rate);
        }
        self.push += level;
    }

    fn tune(&mut self, width: f32, rate: Rate) {
        /// The most that a mode fades, in nepers per second. The many modes in the highs hand their
        /// motion on to each other and to the case, so their noise outlasts any single one.
        const LASTING: f32 = 40.0;
        for (index, (hertz, _)) in MODES.into_iter().enumerate() {
            let place = Place {
                left: width * (1.6 * choice(0, index, "place") - 0.8),
                ahead: 0.0,
            };
            let damping = (PI * LOSS * hertz + 6.0).min(LASTING);
            let (group, lane) = (index / PlacedSines::COUNT, index % PlacedSines::COUNT);
            self.modes[group].tune(lane, hertz.into(), damping, place, rate);
        }
    }

    /// Adds the sound of the knocks. It is as dark as that of the notes, or it would click ahead of
    /// a dark one.
    pub(super) fn render(
        &mut self,
        profile: &Profile,
        rate: Rate,
        [middle, side]: [&mut [f32]; 2],
    ) {
        if self.is_silent() {
            return;
        }
        // Nothing much above this frequency gets through the felt.
        let corner = 1000.0 - 650.0 * profile.case.felt;
        let filter = profile.filter(0.0);
        let pass = step(corner, rate);
        let mut force = [0.0; MOST];
        let force = &mut force[..middle.len()];
        for sample in &mut *force {
            // Smoothed twice, so that the push neither starts nor ends with an edge.
            self.force += pass * (self.push - self.force);
            self.push -= pass * self.push;
            *sample = self.force * pass;
        }
        [self.push, self.force] = [self.push, self.force].map(flush);
        let shares = array::from_fn(|group| {
            array::from_fn(|lane| {
                let (hertz, level) = MODES[group * PlacedSines::COUNT + lane];
                if hertz < rate.highest_partial() {
                    level * filter.gain(hertz)
                } else {
                    0.0
                }
            })
        });
        PlacedSines::render_driven(&mut self.modes, force, &shares, middle, side);
    }

    pub(super) fn is_silent(&self) -> bool {
        self.push <= 0.0 && self.force <= 0.0 && self.modes.iter().all(PlacedSines::is_silent)
    }
}

/// The strings that sound along, from the E above middle C to the highest G of the leads. Lower ones
/// have hardly anything in common with the notes that are played.
const LOWEST: u8 = 64;
const SOUNDING: usize = 16;

/// Strings that nobody plays. What is played sets those in motion that share a frequency with it,
/// and they ring on when it has faded.
///
/// The pedal is down, but whoever plays changes it with the harmony: the strings that do not belong
/// to the chord are damped.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(super) struct Sympathy {
    strings: [PlacedSines; SOUNDING / PlacedSines::COUNT],
    /// The chord that they are damped for, and the echo and the tempo that they are tuned for.
    tuned: Option<(Chord, ShortEcho, Tempo)>,
}

impl Sympathy {
    /// Adds what they sound like while the piano plays `played`.
    pub(super) fn render(
        &mut self,
        played: &[f32],
        profile: &Profile,
        music: &Music,
        [middle, side]: [&mut [f32]; 2],
    ) {
        /// How fast a string takes over a tone at its own frequency, per second.
        const COUPLING: f32 = 0.2;
        let now = (
            music.harmony.chord,
            music.short_echo,
            music.transport.tempo(),
        );
        if self.tuned != Some(now) {
            self.tuned = Some(now);
            self.tune(profile, music);
        }
        let share = 2.0 * COUPLING / music.rate.hertz() as f32;
        let shares = [[share; PlacedSines::COUNT]; SOUNDING / PlacedSines::COUNT];
        PlacedSines::render_driven(&mut self.strings, played, &shares, middle, side);
    }

    fn tune(&mut self, profile: &Profile, music: &Music) {
        let width = profile.width;
        for index in 0..SOUNDING {
            let pitch = Pitch(LOWEST + index as u8);
            // Exactly as the key at this pitch, or they would beat with the long end of its notes.
            let cents = stretch(pitch.0, profile.case.size);
            let hertz = music.frequency(pitch) * f64::from((cents / 1200.0).exp2());
            let hertz = music.in_step(hertz);
            let is_free = music.harmony.chord.tones.contains(pitch.class());
            let damping = if is_free { 0.6 } else { 9.0 };
            let place = Place {
                left: width * (1.4 * choice(pitch.0, 1, "string") - 0.7),
                ahead: width * (1.4 * choice(pitch.0, 2, "string") - 0.7),
            };
            let (group, lane) = (index / PlacedSines::COUNT, index % PlacedSines::COUNT);
            self.strings[group].tune(lane, hertz, damping, place, music.rate);
        }
    }

    pub(super) fn is_silent(&self) -> bool {
        self.strings.iter().all(PlacedSines::is_silent)
    }
}
