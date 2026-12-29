//! A piano: felt hammers, stiff strings in twos and threes on one bridge, a soundboard, and the
//! strings that sound along.
//!
//! At each stroke the contact of hammer and string is computed in small steps, once. It says how
//! strong every partial is. From then on a partial is two tones that fade by themselves. Two coupled
//! strings behave exactly like that, so no string has to be simulated while a note rings.
//!
//! The strings of a key do not know about other keys, except through the strings that sound along.
//! Vibrations along the string and the mixtures of partials that they bring ("phantom partials") are
//! left out: they matter for loud notes in the bass, which this music does not have.

mod board;
mod strings;

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use self::{
    board::{Board, Sympathy, mobility},
    strings::{PARTIALS, Strings, stretch},
};
use super::{Instrument, Profile, quietest};
use crate::{
    audio::{MOST, StereoMut},
    chance::Chance,
    dsp::{Place, PlacedSines, ease},
    element::Element,
    event::{Note, NoteId},
    harmony::Pitch,
    music::Music,
};

/// Notes that may ring together. One more takes the place of the quietest, which is damped.
const RINGING: usize = 8;

/// Voices beyond those for notes that are being damped.
const FADING: usize = 2;

const GROUPS: usize = PARTIALS / PlacedSines::COUNT;

/// Nepers per second by which a damper lets a string fade faster, and those for a string that has
/// to make room at once.
const DAMPER: f32 = 9.0;
const AT_ONCE: f32 = 70.0;

/// Picks one of many pianos of the same make, which differ in the irregularities that [`choice`]
/// draws. The notes of this one fade like those of the one that was measured. With one seed in
/// eight, they fade too slowly at first.
const SEED: u32 = 15_727;

/// One of the fixed irregularities of the instrument, from 0 to 1. They are drawn once and for all,
/// as in a piano that one gets to know.
fn choice(key: u8, index: usize, purpose: &str) -> f32 {
    /// As many as an [`f32`] can tell apart.
    const COUNT: u32 = 1 << 24;
    let slot = u64::from(key) << 32 | index as u64;
    Chance::new(SEED).choose(Element::Leads, slot, purpose, COUNT) as f32 / COUNT as f32
}

/// The instrument.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Piano {
    voices: [Voice; RINGING + FADING],
    board: Board,
    sympathy: Sympathy,
}

/// One note.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Voice {
    /// Groups of partials, from the lowest, with the first and the second tones of each.
    tones: [[PlacedSines; 2]; GROUPS],
    pitch: Option<Pitch>,
    /// The key that is still down.
    held: Option<NoteId>,
    is_damped: bool,
    /// Position in the attack, from 0 to 1, and its change per sample.
    rise: f32,
    slope: f32,
}

impl Instrument for Piano {
    fn note_on(&mut self, note: Note, profile: &Profile, music: &Music) {
        // The hammer stops what still rings on its strings.
        let same = self.voices.iter_mut();
        same.filter(|voice| voice.pitch == Some(note.pitch) && !voice.is_silent())
            .for_each(|voice| voice.damp(AT_ONCE, music));
        let ringing = |voice: &&mut Voice| !voice.is_damped && !voice.is_silent();
        if self.voices.iter_mut().filter(ringing).count() >= RINGING
            && let Some(voice) = quietest(self.voices.iter_mut().filter(ringing), Voice::energy)
        {
            voice.damp(AT_ONCE, music);
        }
        if let Some(voice) = quietest(self.voices.iter_mut(), Voice::energy) {
            *voice = Voice::strike(note, profile, music);
        }
        let strength = note.velocity.gain();
        let knock = profile.level * profile.case.knock * strength;
        self.board.knock(knock, profile.width, music.rate);
    }

    fn note_off(&mut self, id: NoteId) {
        let voice = self.voices.iter_mut().find(|voice| voice.held == Some(id));
        if let Some(voice) = voice {
            voice.held = None;
        }
    }

    fn render(&mut self, profile: &Profile, music: &Music, out: StereoMut<'_>) {
        if self.is_silent() {
            return;
        }
        let (mut middle, mut side) = ([0.0; MOST], [0.0; MOST]);
        let length = out.left.len();
        let (middle, side) = (&mut middle[..length], &mut side[..length]);
        for voice in &mut self.voices {
            let is_free = |pitch: Pitch| music.harmony.chord.tones.contains(pitch.class());
            if voice.held.is_none() && !voice.is_damped && !voice.pitch.is_none_or(is_free) {
                voice.damp(DAMPER, music);
            }
            voice.render(middle, side);
        }
        self.board.render(profile, music.rate, [middle, side]);

        let mut played = [0.0; MOST];
        let played = &mut played[..length];
        played.copy_from_slice(middle);
        self.sympathy.render(played, profile, music, [middle, side]);
        let sides = middle.iter().zip(side);
        for ((left, right), (middle, side)) in out.left.iter_mut().zip(out.right).zip(sides) {
            *left += *middle + *side;
            *right += *middle - *side;
        }
    }

    fn is_silent(&self) -> bool {
        self.voices.iter().all(Voice::is_silent)
            && self.board.is_silent()
            && self.sympathy.is_silent()
    }
}

impl Voice {
    fn strike(note: Note, profile: &Profile, music: &Music) -> Self {
        let case = &profile.case;
        let key = note.pitch.0;
        let (main, strings) = strung(note.pitch, profile, music);
        let strength = note.velocity.gain();

        let mut voice = Self {
            pitch: Some(note.pitch),
            held: Some(note.id),
            slope: 1.0 / (profile.attack * music.rate.hertz() as f32).max(1.0),
            ..Self::default()
        };

        // Up to 4 metres per second, and a tenth of that when played very softly. It changes faster
        // than the loudness, because the music stays within a small range of strengths.
        let speed = 4.0 * strength.powf(2.5);
        let filter = profile.filter(0.0);
        let mut levels = strings.strike(speed, case.felt);
        for (index, level) in levels.iter_mut().enumerate() {
            let hertz = main as f32 * strings.ratio(index + 1);
            *level *= mobility(hertz) * (hertz / main as f32).powf(-0.6);
            *level *= (filter.gain(hertz) / filter.gain(main as f32)).min(1.0);
            if hertz > music.rate.highest_partial() {
                *level = 0.0;
            }
        }
        // Every key is as loud as the others, which is what a technician regulates.
        let power: f32 = levels.iter().map(|level| level * level).sum();
        let level = profile.level * strength / power.sqrt().max(f32::MIN_POSITIVE);

        // The strings of the upper keys are lighter and hand over their energy more quickly. How
        // far apart they are tuned decides how loud the long end of a note is, so a tuner listens
        // for that, and keeps to the same share of what the bridge takes.
        let pull = |hertz: f32| (hertz / 262.0).powf(0.7) * mobility(hertz);
        let apart = profile.detune * pull(main as f32) * (0.85 + 0.3 * choice(key, 0, "apart"));
        let bridge = case.bridge() * (main as f32 / 262.0).powf(0.7);
        for (index, part) in levels.into_iter().enumerate() {
            if part == 0.0 {
                continue;
            }
            let hertz = tuned(main, &strings, index + 1, music);
            let bridge = bridge * mobility(hertz as f32);
            let tones = strings.tones(index + 1, bridge, apart);
            let (group, lane) = (index / PlacedSines::COUNT, index % PlacedSines::COUNT);
            // Both tones of a partial turn by as much, which leaves how they fade together alone.
            let (sin, cos) = (TAU * music.cycle(hertz)).sin_cos();
            let start = [cos, sin].map(|share| share as f32 * part * level);
            for (which, tone) in tones.into_iter().enumerate() {
                let place = place(key, index, which, profile.width);
                let tones = &mut voice.tones[group][which];
                tones.tune(lane, hertz, tone.damping, place, music.rate);
                tones.strike(lane, start.map(|start| start * tone.level));
            }
        }
        voice
    }

    fn damp(&mut self, damping: f32, music: &Music) {
        self.is_damped = true;
        let groups = self.tones.iter_mut().flatten();
        groups.for_each(|tones| tones.damp(damping, music.rate));
    }

    fn render(&mut self, middle: &mut [f32], side: &mut [f32]) {
        if self.is_silent() {
            return;
        }
        if self.rise >= 1.0 {
            for tones in &mut self.tones {
                PlacedSines::render(tones, middle, side);
            }
            return;
        }
        let mut own = [[0.0; MOST]; 2];
        let [own_middle, own_side] = own.each_mut().map(|own| &mut own[..middle.len()]);
        for tones in &mut self.tones {
            PlacedSines::render(tones, own_middle, own_side);
        }
        let own = own_middle.iter().zip(own_side);
        for ((middle, side), (own_middle, own_side)) in middle.iter_mut().zip(side).zip(own) {
            self.rise = (self.rise + self.slope).min(1.0);
            let level = ease(self.rise);
            *middle += *own_middle * level;
            *side += *own_side * level;
        }
    }

    fn energy(&self) -> f32 {
        let groups = self.tones.iter().flatten();
        groups.map(PlacedSines::energy).sum()
    }

    fn is_silent(&self) -> bool {
        self.energy() <= 0.0
    }
}

/// The frequency that a tuner gives a key, and its strings.
fn strung(pitch: Pitch, profile: &Profile, music: &Music) -> (f64, Strings) {
    let cents = f64::from(stretch(pitch.0, profile.case.size));
    let main = music.frequency(pitch) * (cents / 1200.0).exp2();
    (main, Strings::new(pitch.0, main as f32, &profile.case))
}

/// The frequency of a partial, counted from 1.
fn tuned(main: f64, strings: &Strings, partial: usize, music: &Music) -> f64 {
    music.in_step(main * f64::from(strings.ratio(partial)))
}

/// Where one of the tones of a partial is heard.
///
/// The soundboard sends every partial somewhere else, the more so the higher it is, and the second
/// tone to another side than the first one, so that the sound opens as it fades. Both reach the
/// sides with the same delay, because the cycles of the two would otherwise not match there.
fn place(key: u8, index: usize, which: usize, width: f32) -> Place {
    let left = 2.0 * choice(key, 2 * index + which, "left") - 1.0;
    let ahead = 2.0 * choice(key, index, "ahead") - 1.0;
    let wide = (index + 1) as f32 / (index + 2) as f32;
    // Low keys are on the left, as the player hears it.
    let row = (72.0 - f32::from(key)) / 60.0;
    Place {
        left: width * (row + [0.4, 0.6][which] * wide * left).clamp(-0.8, 0.8),
        ahead: width * 0.85 * wide * ahead,
    }
}

/// The frequencies of all partials of a note, from the lowest.
#[cfg(any(test, feature = "test-sound"))]
pub(crate) fn partials(pitch: Pitch, profile: &Profile, music: &Music) -> Vec<f64> {
    let (main, strings) = strung(pitch, profile, music);
    let partials = 1..=PARTIALS;
    partials
        .map(|partial| tuned(main, &strings, partial, music))
        .collect()
}

#[cfg(test)]
mod tests;
