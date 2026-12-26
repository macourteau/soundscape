//! Held sounds made of sines: organs, reeds, pads and basses.
//!
//! Each partial is a pair of tones a fraction of a hertz apart, one in the centre and a weaker one
//! that is opposite on the two sides, so that the partial leans slowly from one side to the other.
//! In unison it is three tones, of which the two weaker ones lean to one side each. Tones detuned in
//! hertz sway equally slowly in every register, while detuning a whole waveform would make its upper
//! partials tremble. The filter is a gain for each partial.
//!
//! Voices can go through a curve, one by one, because it would turn a chord into tones between its
//! notes. Noise around the first partials, the breath of a flute, belongs to the voice as well and
//! goes the same way.
//!
//! Partials settle on the pitches of notes, as in an organ whose stops share their pipes. A true fifth
//! harmonic lies 14 cents below the major third that other notes play, and would tremble with it.
//!
//! Some partials are too far from any note to settle, such as the seventh harmonic, and some lie on a
//! note a semitone from another. Where two of different notes would tremble, the weaker one gives way
//! for as long as the other sounds. Beside a stronger tone so close to it, little else is heard of it.
//! A drone lies below what other elements play and cannot hear them. It knows the chord, so its
//! harmonics give way to the notes of that.

use std::{array, f32::consts::PI};

use serde::{Deserialize, Serialize};

use super::{
    Instrument, PARTIALS, Partial, Profile,
    held_note::{HeldNote, repeated},
    profile::same_ratio,
    unison::{as_loud, openness, strength_at},
};
use crate::{
    audio::{MOST, SAMPLE_RATE, StereoMut, flush},
    chance::Chance,
    dsp::{
        BANDS, Curve, LANES, Levels, LowPasses, Resonators, SineStacks, SlowHighPass, Swells,
        Tuning, WhiteNoise, centre_and_side, side, width_at,
    },
    element::Element,
    event::{Note, NoteId},
    harmony::Pitch,
    music::Music,
    time::SampleTime,
};

/// Enough for a chord of five and the tails of the one before it.
const VOICES: usize = 10;

/// Width in hertz of the breath around a partial. Narrower bands flutter more.
const BREATH_WIDTH: f32 = 200.0;

/// The first of the [`WhiteNoise`]s that breath is made of. Notes take turns with the 128
/// from here on, so that those that sound together, in whatever element, have a breath of their
/// own.
const FIRST_SOURCE: u8 = 128;

/// Middles of the bands that a finger on a string is heard in, in hertz, and their width.
const FINGER_BANDS: [f32; BANDS] = [350.0, 700.0, 1400.0, 2800.0];
const FINGER_WIDTH: f32 = 400.0;

/// Seconds in which the noise of the finger fades to about a third.
const FINGER_FADES: f32 = 0.01;

/// The [`WhiteNoise`] that the finger is made of.
const FINGER_SOURCE: u8 = 8;

/// Hertz between a partial and the pitch of a note that may stay, as for [`Profile::detune`]. They
/// only make the sound sway.
const SWAYS: f64 = 1.0;

/// The farthest that a partial moves to the pitch of a note, in cents. The harmonics that agree with
/// a note of the scale are up to 14 away. The seventh, the eleventh and the thirteenth, 31 to 49
/// away, stay where they are: a move that far would be heard.
const FARTHEST: f64 = 20.0;

/// The fastest that two partials tremble. Tones farther apart are only rough together.
const FASTEST: f32 = 25.0;

/// The level, as a share of that at the top of the envelope, above which others give way to a note
/// that has been released.
const PRESENT: f32 = 0.05;

/// Seconds in which a partial gives way to another, all but a third of it, or comes back.
const YIELDS: f32 = 1.0;

/// The instrument.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Harmonic {
    voices: [Voice; VOICES],
    finger: Finger,
    swells: Swells,
    high_pass: SlowHighPass,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Voice {
    note: HeldNote,
    /// Frequency of the note.
    hertz: f32,
    /// Share of the filter's sweep that is still ahead.
    sweep: f32,
    /// Where the companions of unison are in their coming and going, from 0 to 1.
    swell: f32,
    /// Whether it was silent until the note that has just started.
    is_new: bool,
    is_drone: bool,
    groups: [Group; PARTIALS / LANES],
    breath: Breath,
}

/// Some of the partials of a voice.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Group {
    /// Frequencies as multiples of the note's, before they settle.
    ratio: [f32; LANES],
    /// Strength before the envelope, the filter and the motion.
    level: [f32; LANES],
    damping: [f32; LANES],
    /// Frequencies in hertz, after they have settled.
    hertz: [f32; LANES],
    /// Whether there is a stronger tone that they would tremble with.
    gives_way: [bool; LANES],
    /// How far they have given way to it, from 0 to 1.
    yielded: [f32; LANES],
    sines: SineStacks,
}

/// A partial as those of other notes meet it.
#[derive(Debug, Default, Clone, Copy)]
struct Tone {
    hertz: f32,
    /// Its level with the note at the top of its envelope, or 0 if others need not give way to it.
    strength: f32,
}

/// The short noise of a finger that leaves the string. One is enough for all voices, because it is
/// gone before the next note.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Finger {
    /// What is left of it, as a share of a note at full level.
    level: f32,
    bands: Resonators,
}

/// Noise around the first partials of a voice.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Breath {
    /// Picks the [`WhiteNoise`].
    source: u8,
    /// Those in the centre, and those that are opposite on the two sides.
    bands: Resonators,
}

impl Instrument for Harmonic {
    fn note_on(&mut self, note: Note, profile: &Profile, music: &Music) {
        let hertz = music.frequency(note.pitch) as f32;
        let voices = self.voices.iter();
        let voices = voices.map(|voice| (&voice.note, voice.hertz, &voice.groups));
        let before = repeated(voices, hertz)
            .map(|groups| groups.each_ref().map(|group| group.sines.clone()));
        let voice = self
            .voices
            .iter_mut()
            .min_by(|a, b| a.note.weight().total_cmp(&b.note.weight()))
            .expect("there is at least one voice");
        voice.start(note, profile, music);
        self.finger.level = profile.finger * note.velocity.gain();
        if let Some(before) = before {
            for (group, before) in voice.groups.iter_mut().zip(&before) {
                group.sines.join(before);
            }
        }
        self.find_clashes(profile, music);
    }

    fn note_off(&mut self, id: NoteId) {
        for voice in &mut self.voices {
            voice.note.release(id);
        }
    }

    fn give_way(&mut self, seconds: f32) {
        for voice in &mut self.voices {
            voice.note.give_way(seconds);
        }
    }

    fn render(&mut self, profile: &Profile, music: &Music, out: StereoMut<'_>) {
        let (samples, ticks) = (out.left.len(), out.ticks);
        self.swells.advance(profile.motion_time, ticks);
        let tide = profile.tide(music.transport);
        // The level belongs to the loudness of the instrument, not to its tone.
        let curve = (profile.drive > 0.0)
            .then(|| Curve::new(profile.drive / profile.level, profile.offset));
        let mut tones = [[0.0; MOST]; 2];
        // Notes fade, the chord changes, and the profile may turn into another one while a note is held.
        // Once a second is often enough.
        let SampleTime(now) = music.transport.time();
        if now.is_multiple_of(u64::from(SAMPLE_RATE)) {
            self.find_clashes(profile, music);
        }
        for (index, voice) in self.voices.iter_mut().enumerate() {
            if voice.note.is_silent() {
                continue;
            }
            for group in &mut voice.groups {
                group.give_way(ticks);
            }
            let pulse = pulse(self.swells.gain(VOICES * PARTIALS + index, 1.0), profile);
            let motion = |partial, ratio| {
                self.swells.gain(index * PARTIALS + partial, profile.motion) * pulse(ratio)
            };
            if let Some(curve) = curve {
                let mut clean = [[0.0; MOST]; 2];
                let own = clean.each_mut().map(|tone| &mut tone[..samples]);
                voice.render(profile, tide, motion, music, ticks, own);
                add_bent(curve, &clean, &mut tones);
            } else {
                let shared = tones.each_mut().map(|tone| &mut tone[..samples]);
                voice.render(profile, tide, motion, music, ticks, shared);
            }
        }
        let shared = tones.each_mut().map(|tone| &mut tone[..samples]);
        self.finger.render(profile, music, ticks, shared);
        // Also for a clean sound. If it stopped when a drive fades to nothing, its small shift of
        // phase would end in a click.
        self.high_pass.process(
            music.rate,
            tones.each_mut().map(|tone| &mut tone[..samples]),
        );
        let [centre, side] = tones;
        let tones = centre.into_iter().zip(side);
        for ((left, right), (centre, side)) in out.left.iter_mut().zip(out.right).zip(tones) {
            *left += centre + side;
            *right += centre - side;
        }
    }

    fn is_silent(&self) -> bool {
        self.voices.iter().all(|voice| voice.note.is_silent())
    }
}

impl Harmonic {
    /// Finds out which partials give way to a tone that they would tremble with.
    fn find_clashes(&mut self, profile: &Profile, music: &Music) {
        let voices = self.voices.each_ref().map(|voice| voice.tones(profile));
        for (index, voice) in self.voices.iter_mut().enumerate() {
            for (partial, own) in voices[index].iter().enumerate() {
                // The first partial carries the note and never gives way.
                let gives_way = partial > 0
                    && own.strength > 0.0
                    && (has_stronger(&voices, index, *own)
                        || voice.is_drone && meets_chord(own.hertz, music));
                let group = &mut voice.groups[partial / LANES];
                let lane = partial % LANES;
                group.gives_way[lane] = gives_way;
                // A partial that has not been heard yet has nothing to fade.
                if voice.is_new {
                    group.yielded[lane] = if gives_way { 1.0 } else { 0.0 };
                }
            }
            voice.is_new = false;
        }
    }
}

/// Whether another voice than this one has a stronger tone that its own would tremble with.
fn has_stronger(voices: &[[Tone; PARTIALS]; VOICES], voice: usize, own: Tone) -> bool {
    voices.iter().enumerate().any(|(other, tones)| {
        // Of two that are equally strong, one has to be chosen.
        let is_stronger = |tone: &Tone| {
            let order = tone.strength.total_cmp(&own.strength);
            order.then(voice.cmp(&other)).is_gt()
        };
        let clashes = |tone: &Tone| is_stronger(tone) && tremble(own.hertz, tone.hertz);
        other != voice && tones.iter().any(clashes)
    })
}

/// Whether a tone would tremble with a note of the chord.
fn meets_chord(hertz: f32, music: &Music) -> bool {
    let nearest = Pitch::nearest(hertz.into()).0;
    let near = (nearest - 1..=nearest + 1).map(Pitch);
    let mut chord = near.filter(|pitch| music.harmony.chord.tones.contains(pitch.class()));
    chord.any(|pitch| tremble(hertz, music.frequency(pitch) as f32))
}

/// Whether two tones are heard as one that trembles. Those farther apart than a third of the band that
/// an ear hears as one place are two tones.
fn tremble(a: f32, b: f32) -> bool {
    let band = 24.7 * (4.37e-3 * a.max(b) + 1.0);
    let apart = (a - b).abs();
    apart > SWAYS as f32 && apart < FASTEST.min(band / 3.0)
}

/// What turns the partials of a sawtooth, given by their ratios, into those of a pulse wave as far
/// as the narrowing says. `swell`, from 0 to 1, moves its width from an eighth of a cycle to a half.
///
/// Up to the sixteenth partial, none comes and goes twice a second if a swell lasts 13 seconds or
/// more.
fn pulse(swell: f32, profile: &Profile) -> impl Fn(f32) -> f32 {
    let narrowing = profile.narrowing;
    let width = 0.13 + 0.37 * swell;
    // Divided by the first, the first partial is always as strong as that of the sawtooth. Divided
    // by the second, all of them together are.
    let first = (PI * width).sin();
    let all = (3.0 * width * (1.0 - width)).sqrt();
    let level = first + profile.evenness * (all - first);
    move |ratio| {
        if narrowing <= 0.0 {
            return 1.0;
        }
        let of_pulse = (PI * width * ratio).sin().abs() / level;
        // A mix of both waves. If the narrowing set the width instead, a sound that starts to turn
        // into a pulse would lose its even partials at once.
        1.0 + narrowing * (of_pulse - 1.0)
    }
}

/// Keeps breath out of the lowest range, where a band as wide as [`BREATH_WIDTH`] is a rumble.
fn above_rumble(hertz: f32) -> f32 {
    (1.0 + (150.0 / hertz).powi(4)).recip()
}

/// Adds a sound that consists of a centre and a side tone to others, after a curve has bent what is
/// heard on the left and what is heard on the right.
fn add_bent(curve: Curve, clean: &[[f32; MOST]; 2], [centre, side]: &mut [[f32; MOST]; 2]) {
    let clean = clean[0].iter().zip(&clean[1]);
    for ((&same, &opposite), (centre, side)) in clean.zip(centre.iter_mut().zip(side)) {
        let left = curve.at(same + opposite) * 0.5;
        let right = curve.at(same - opposite) * 0.5;
        *centre += left + right;
        *side += left - right;
    }
}

impl Voice {
    fn start(&mut self, note: Note, profile: &Profile, music: &Music) {
        // A voice that still sounds keeps its phases, so that taking it over cannot click.
        let fresh = self.note.is_silent();
        self.note.start(note, profile);
        self.breath.source = FIRST_SOURCE + (note.id.0 % 128) as u8;
        self.sweep = 1.0;
        let chance = Chance::new(note.id.0);
        let random = |partial: usize, purpose| {
            chance.draw(note.element, partial as u64, purpose) as f64 / u64::MAX as f64
        };
        let fundamental = music.frequency(note.pitch);
        self.hertz = fundamental as f32;
        let highest = music.rate.highest_partial();
        for (index, partial) in profile.partials.iter().enumerate() {
            let group = &mut self.groups[index / LANES];
            let lane = index % LANES;
            group.set(lane, partial, self.hertz, highest);
            let hertz = settled(fundamental * f64::from(partial.ratio), music);
            group.hertz[lane] = hertz as f32;

            // Every partial sways at its own rates, from its own place between the sides. The
            // companions are on either side of it in pitch too.
            let [sharp, flat] = ["sway", "flat sway"]
                .map(|purpose| f64::from(profile.detune) * (0.6 + 0.8 * random(index, purpose)));
            let sines = &mut group.sines;
            let apart = [sharp as f32, -flat as f32];
            sines.tune(lane, hertz - sharp / 2.0, apart, music.rate);
            if fresh {
                let place = |sine| random(index, sine) * f64::from(1.0 - profile.pluck);
                sines.place(lane, place("centre"), ["side", "flat side"].map(place));
            }
        }
        if fresh {
            self.swell = 0.0;
        }
        self.is_new = fresh;
        self.is_drone = note.element == Element::Drone;
    }

    /// Whether others have to give way to its partials, for as long as something is heard of it. A note
    /// that makes room for the next one does not count, or that one would begin without some of its
    /// own.
    fn is_met(&self) -> bool {
        !self.note.gives_way() && self.note.weight() > PRESENT
    }

    fn tones(&self, profile: &Profile) -> [Tone; PARTIALS] {
        let filter = profile.filter(0.0);
        let makeup = filter.gain(self.groups[0].ratio[0] * self.hertz).recip();
        let note = if self.is_met() {
            self.note.strength() * makeup
        } else {
            0.0
        };
        array::from_fn(|partial| {
            let (group, lane) = (&self.groups[partial / LANES], partial % LANES);
            let hertz = group.hertz[lane];
            Tone {
                hertz,
                strength: group.level[lane] * filter.gain(hertz) * note,
            }
        })
    }

    /// Adds the part of the block that lasts for some ticks.
    fn render(
        &mut self,
        profile: &Profile,
        tide: f32,
        motion: impl Fn(usize, f32) -> f32,
        music: &Music,
        ticks: usize,
        mut tones: [&mut [f32]; 2],
    ) {
        let seconds = ticks as f32 / SAMPLE_RATE as f32;
        self.sweep = flush(self.sweep * (-4.6 * seconds / profile.sweep_time).exp());
        let filter = profile.filter(profile.sweep * self.sweep + tide);
        // The first partial keeps its level, so that a darker sound is not a quieter one and high
        // notes are as strong as low ones.
        let makeup = filter.gain(self.groups[0].ratio[0] * self.hertz).recip();
        let envelope = self.note.advance(profile, ticks) * makeup;
        let highest = music.rate.highest_partial();
        for (group, partials) in self.groups.iter_mut().zip(profile.partials.chunks(LANES)) {
            group.follow(partials, self.hertz, highest);
        }
        let unison = profile.unison;
        self.swell = unison.later(self.swell, seconds);
        let open = openness(self.swell);
        for (index, group) in self.groups.iter_mut().enumerate() {
            let mut gains = [0.0; LANES];
            let mut levels = Levels::default();
            for lane in 0..LANES {
                let hertz = group.ratio[lane] * self.hertz;
                let swell = motion(index * LANES + lane, group.ratio[lane]);
                let level = group.level[lane] * (1.0 - group.yielded[lane]);
                gains[lane] = level * filter.gain(hertz) * swell * envelope;
                if gains[lane] <= 0.0 {
                    continue;
                }
                let alone = side(width_at(hertz, profile.width));
                let strength = open * strength_at(hertz);
                let companions = unison.companions(alone, strength, profile.width);
                levels.main[lane] = gains[lane] * as_loud(&companions);
                for (companion, shares) in companions.iter().enumerate() {
                    for (row, share) in shares.iter().enumerate() {
                        levels.companions[companion][row][lane] = levels.main[lane] * share;
                    }
                }
            }
            if index == 0 && profile.air > 0.0 {
                let hertz = array::from_fn(|band| group.ratio[band] * self.hertz);
                let shares = hertz.map(|hertz| centre_and_side(width_at(hertz, profile.width)));
                let gains = array::from_fn(|row| {
                    array::from_fn(|band| gains[band] * shares[band][row] * profile.air)
                });
                let tones = tones.each_mut().map(|tone| &mut **tone);
                self.breath.render(music, hertz, gains, tones);
            }
            let tones = tones.each_mut().map(|tone| &mut **tone);
            let sines = &mut group.sines;
            sines.render(&levels, seconds, tones);
            group.fade(seconds);
        }
    }
}

impl Finger {
    /// Adds the part of the block that lasts for some ticks.
    fn render(&mut self, profile: &Profile, music: &Music, ticks: usize, tones: [&mut [f32]; 2]) {
        /// 100 dB below full level.
        const SILENT: f32 = 1e-5;
        if self.level < SILENT {
            *self = Self::default();
            return;
        }
        let filter = profile.filter(0.0);
        let highest = music.rate.highest_partial();
        let gains = FINGER_BANDS.map(|hertz| {
            let is_heard = hertz < highest;
            let gain = self.level * profile.level * filter.gain(hertz);
            if is_heard { gain } else { 0.0 }
        });
        let samples = tones[0].len();
        let mut noise = [[0.0; 2]; MOST];
        let skirts = LowPasses {
            stages: 2,
            corner: FINGER_WIDTH,
        };
        let time = music.transport.time();
        let mut white = WhiteNoise::new(FINGER_SOURCE, time, music.rate, skirts);
        for noise in &mut noise[..samples] {
            *noise = white.draw();
        }
        let tuning = Tuning::new(FINGER_BANDS.map(f64::from), FINGER_WIDTH, &white);
        // In the middle, like the string.
        let gains = [gains, [0.0; BANDS]];
        self.bands.render(&noise[..samples], &tuning, gains, tones);
        let seconds = ticks as f32 / SAMPLE_RATE as f32;
        self.level *= (-seconds / FINGER_FADES).exp();
    }
}

impl Breath {
    /// Adds noise around partials at some frequencies, each as loud as a sine with the same gain.
    fn render(
        &mut self,
        music: &Music,
        hertz: [f32; BANDS],
        gains: [[f32; BANDS]; 2],
        tones: [&mut [f32]; 2],
    ) {
        /// The root of 3 / 2, because a sine has a power of 1 / 2 and the noise one of 1 / 3.
        const AS_LOUD: f32 = 1.224_745;
        let samples = tones[0].len();
        let mut noise = [[0.0; 2]; MOST];
        // Far from its middle, a band falls like two low-passes.
        let skirts = LowPasses {
            stages: 2,
            corner: BREATH_WIDTH,
        };
        let mut white = WhiteNoise::new(self.source, music.transport.time(), music.rate, skirts);
        for noise in &mut noise[..samples] {
            *noise = white.draw();
        }
        let shares = hertz.map(|hertz| AS_LOUD * above_rumble(hertz));
        let gains = gains.map(|row| array::from_fn(|band| row[band] * shares[band]));
        let tuning = Tuning::new(hertz.map(f64::from), BREATH_WIDTH, &white);
        self.bands.render(&noise[..samples], &tuning, gains, tones);
    }
}

/// Where a partial at this frequency sounds: on the pitch of the nearest note, if it would tremble
/// with that and does not have to move far.
fn settled(hertz: f64, music: &Music) -> f64 {
    let nearest = music.frequency(Pitch::nearest(hertz));
    let cents = 1200.0 * (nearest / hertz).log2();
    if (nearest - hertz).abs() > SWAYS && cents.abs() < FARTHEST {
        nearest
    } else {
        hertz
    }
}

impl Group {
    fn set(&mut self, lane: usize, partial: &Partial, own: f32, highest: f32) {
        self.ratio[lane] = partial.ratio;
        let is_played = partial.ratio * own < highest;
        self.level[lane] = if is_played { partial.level } else { 0.0 };
        self.damping[lane] = partial.damping;
    }

    /// Takes the present levels from the profile, whose partials belong to a note at `own` hertz.
    /// One that has given way to another is silent, and one that fades by itself goes its own way.
    fn follow(&mut self, partials: &[Partial], own: f32, highest: f32) {
        for (lane, partial) in partials.iter().enumerate() {
            let ratio = self.ratio[lane];
            if self.damping[lane] <= 0.0 {
                let stays = ratio * own < highest && same_ratio(ratio, partial.ratio);
                self.level[lane] = if stays { partial.level } else { 0.0 };
            }
        }
    }

    /// Weakens the partials that give way, and brings others back.
    fn give_way(&mut self, ticks: usize) {
        let kept = (-(ticks as f32) / (YIELDS * SAMPLE_RATE as f32)).exp();
        for (yielded, gives_way) in self.yielded.iter_mut().zip(self.gives_way) {
            let target = if gives_way { 1.0 } else { 0.0 };
            *yielded = target + flush((*yielded - target) * kept);
        }
    }

    /// Weakens the partials that fade by themselves.
    fn fade(&mut self, seconds: f32) {
        for (level, damping) in self.level.iter_mut().zip(self.damping) {
            if damping > 0.0 {
                *level = flush(*level * (-damping * seconds).exp());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;
    use crate::{
        harmony::{Chord, PitchClass},
        instruments::{InstrumentId, harmonics, profile::sawtooth, testing::Player},
        test_sound::{Recording, level_at},
    };

    /// A plain player of this method, with only the changes given.
    fn player(profile: &Profile) -> Player {
        // Not a drone, whose harmonics give way to the chord.
        let mut player = Player::new(InstrumentId::Hollow);
        player.profile = *profile;
        player
    }

    #[test]
    fn plays_the_partials_of_the_profile_at_their_pitch_or_that_of_a_note() {
        let mut player = player(&Profile {
            partials: harmonics(&[1.0, 0.0, 0.5, 0.0, 0.5, 0.0, 0.5]),
            ..Profile::PLAIN
        });
        player.press(69);
        player.play(0.5);
        let heard = player.play(1.0);
        let strength = 100.0 / 127.0;
        for (hertz, level) in [
            (440.0, 1.0),
            (880.0, 0.0),
            // E and C sharp. The seventh harmonic is too far from G.
            (1318.5, 0.5),
            (2217.5, 0.5),
            (3080.0, 0.5),
            // The Hann window shows half of a tone that is one cycle off.
            (441.0, 0.5),
        ] {
            let level = level * strength;
            let amplitude = heard.amplitude(hertz);
            assert!((amplitude - level).abs() < 0.03, "{hertz}: {amplitude}");
        }
    }

    #[test]
    fn the_weaker_of_two_partials_gives_way_while_the_other_note_sounds() {
        const STRENGTH: f32 = 100.0 / 127.0;
        let mut player = player(&Profile {
            partials: harmonics(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.5]),
            release: 1.0,
            ..Profile::PLAIN
        });
        // The seventh harmonic of an E, and a D that is 21 Hz above it.
        let [seventh, d] = [1153.7, 1174.7];
        let mut hear = |change: fn(&mut Player)| {
            change(&mut player);
            player.play(6.0);
            let heard = player.play(1.0);
            [164.8, seventh, d].map(|hertz| heard.amplitude(hertz) / STRENGTH)
        };
        let alone = hear(|player| player.press(52));
        let together = hear(|player| player.press(86));
        let again = hear(|player| player.release(86));
        println!("{alone:.3?} {together:.3?} {again:.3?}");
        assert!(alone[1] > 0.45 && again[1] > 0.45);
        assert!(together[1] < 0.01, "it would tremble");
        assert!(together[2] > 0.95, "the stronger one stays");
        assert!([alone, together, again].iter().all(|[e, ..]| *e > 0.95));
    }

    #[test]
    fn a_partial_stays_away_while_one_of_two_stronger_notes_sounds() {
        let mut player = player(&Profile {
            partials: harmonics(&[1.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.2]),
            release: 1.0,
            ..Profile::PLAIN
        });
        // The seventh harmonic of an E, a D and the fourth harmonic of another.
        for pitch in [52, 62, 86] {
            player.press(pitch);
        }
        player.play(3.0);
        player.release(86);
        player.play(6.0);
        assert!(player.play(1.0).amplitude(1153.7) < 0.005);
    }

    #[test]
    fn harmonics_of_a_drone_give_way_to_the_chord() {
        // The octave of a D, with and without a C sharp in the chord.
        let octaves = |id| {
            [&[4, 7][..], &[4, 7, 11]].map(|chord| {
                let mut player = Player::new(id);
                player.music.harmony.chord = Chord::new(PitchClass::D, chord);
                player.press(50);
                player.play(12.0);
                player.play(2.0).amplitude(293.7)
            })
        };
        let [without, with] = octaves(InstrumentId::SlowOrgan);
        assert!(with < without * 0.01, "{with} {without}");
        // Pads play the chord themselves and know which notes are there.
        let [without, with] = octaves(InstrumentId::WarmAnalogue);
        assert!(with > without * 0.99, "{with} {without}");
    }

    #[test]
    fn partials_that_carry_a_note_never_give_way() {
        let mut player = player(&Profile::PLAIN);
        for pitch in [60, 61] {
            player.press(pitch);
        }
        player.play(6.0);
        let heard = player.play(1.0);
        for hertz in [261.6, 277.2] {
            assert!(heard.amplitude(hertz) > 0.7, "{hertz}");
        }
    }

    #[test]
    fn a_bass_note_does_not_lose_partials_to_the_one_before() {
        // The octave of the second note is 17 Hz above the fourth harmonic of the first.
        let play = |first: Option<u8>| {
            let mut player = player(&Profile {
                partials: harmonics(&[0.3, 0.3, 0.3, 1.0]),
                ..Profile::PLAIN
            });
            if let Some(first) = first {
                player.press(first);
                player.play(2.0);
                player.instrument.get_mut().give_way(0.02);
            }
            player.press(50);
            player.play(0.2);
            player.play(0.5).amplitude(293.7)
        };
        let [after, alone] = [play(Some(37)), play(None)];
        assert!((after / alone - 1.0).abs() < 0.05, "{after} {alone}");
    }

    #[test]
    fn sounding_note_follows_the_levels_and_keeps_its_pitches() {
        let mut player = player(&Profile {
            partials: harmonics(&[1.0, 0.5, 0.5]),
            sustain: 0.5,
            ..Profile::PLAIN
        });
        player.press(69);
        player.play(2.0);
        let before = player.play(1.0).amplitude(440.0);
        player.profile.partials = harmonics(&[1.0, 0.25, 0.0, 0.5]);
        // Another partial in the same place belongs to the next note.
        player.profile.partials[2] = Partial::steady(3.5, 0.5);
        player.profile.sustain = 1.0;
        player.profile.level = 0.75;
        player.play(1.0);
        let after = player.play(1.0);
        for (ratio, level) in [
            (1.0, 1.5),
            (2.0, 0.375),
            (3.0, 0.0),
            (3.5, 0.0),
            (4.0, 0.75),
        ] {
            let heard = after.amplitude(440.0 * ratio) / before;
            assert!((heard - level).abs() < 0.01, "{ratio}: {heard}");
        }
    }

    #[test]
    fn brightness_opens_the_filter_of_a_sounding_note() {
        let mut player = player(&Profile {
            partials: harmonics(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]),
            cutoff: 800.0,
            ..Profile::PLAIN
        });
        player.press(57);
        let levels = [0.0, 0.5, 1.0].map(|brightness| {
            player.profile.brightness = brightness;
            player.play(0.5);
            let heard = player.play(1.0);
            [220.0, 1760.0].map(|hertz| heard.amplitude(hertz))
        });
        assert!(levels[1][1] > levels[0][1] * 3.0, "{levels:?}");
        assert!(levels[2][1] > levels[1][1] * 3.0, "{levels:?}");
        assert!((levels[2][0] / levels[0][0] - 1.0).abs() < 0.01);
    }

    #[test]
    fn sweep_closes_the_filter_and_damping_removes_partials() {
        let upper = |profile| {
            let mut player = player(&Profile {
                partials: harmonics(&[1.0, 1.0]),
                cutoff: 300.0,
                ..profile
            });
            player.press(69);
            let heard = player.play(3.0);
            [0.1, 2.5].map(|start| heard.between(start, start + 0.2).amplitude(880.0))
        };
        let [early, late] = upper(Profile {
            sweep: 2.0,
            sweep_time: 1.0,
            ..Profile::PLAIN
        });
        assert!(early > late * 1.5, "sweep: {early} {late}");
        let mut damped = harmonics(&[1.0, 1.0]);
        damped[1].damping = 2.0;
        let mut player = player(&Profile {
            partials: damped,
            ..Profile::PLAIN
        });
        player.press(69);
        let heard = player.play(2.2);
        let level = |start, hertz| heard.between(start, start + 0.2).amplitude(hertz);
        let fall = level(1.9, 880.0) / level(0.9, 880.0);
        assert!((fall - (-2.0_f32).exp()).abs() < 0.02, "damping: {fall}");
        assert!((level(1.9, 440.0) / level(0.9, 440.0) - 1.0).abs() < 0.01);
    }

    #[test]
    fn taking_over_a_voice_does_not_click() {
        let mut player = player(&Profile::PLAIN);
        for pitch in 40..40 + VOICES as u8 {
            player.press(pitch);
        }
        player.play(1.0);
        let before = player.play(0.5);
        let usual = before.steepest();
        player.press(50);
        let across = before.then(player.play(0.05)).steepest();
        assert!(across < usual * 1.3, "{usual} {across}");
    }

    #[test]
    fn partials_too_high_for_the_sample_rate_are_left_out() {
        let mut player = player(&Profile {
            partials: harmonics(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]),
            ..Profile::PLAIN
        });
        // The eighth partial of this A lies at 28 kHz and would be heard at 20 kHz.
        player.press(105);
        assert!(player.play(1.0).peak() <= 0.0);
    }

    #[test]
    fn new_note_takes_a_released_voice_before_a_held_one() {
        let mut player = player(&Profile {
            release: 5.0,
            ..Profile::PLAIN
        });
        for pitch in 60..60 + VOICES as u8 {
            player.press(pitch);
        }
        player.play(1.0);
        player.release(64);
        player.press(90);
        player.play(0.5);
        let heard = player.play(1.0);
        let hertz = |pitch: f64| 440.0 * ((pitch - 69.0) / 12.0).exp2();
        for held in (60..60 + VOICES as u8).filter(|&pitch| pitch != 64) {
            assert!(heard.amplitude(hertz(held.into())) > 0.7, "{held}");
        }
        assert!(heard.amplitude(hertz(64.0)) < 0.1);
    }

    #[test]
    fn sides_differ_little_in_the_bass_and_more_towards_the_top() {
        /// The first partial at 110 Hz, and the sixteenth.
        const HERTZ: [f64; 2] = [110.0, 1760.0];
        let mut partials = harmonics(&[1.0; PARTIALS]);
        partials[1..PARTIALS - 1].fill(Partial::NONE);
        // Strength of what the sides do not share, against what they do.
        let differences = |width| {
            let mut player = player(&Profile {
                partials,
                width,
                detune: 0.5,
                ..Profile::PLAIN
            });
            player.press(45);
            player.play(1.0);
            let heard = player.play(1.0);
            let mut opposite = heard.clone();
            for right in &mut opposite.right {
                *right = -*right;
            }
            HERTZ.map(|hertz| opposite.mono().amplitude(hertz) / heard.mono().amplitude(hertz))
        };
        assert!(differences(0.0).iter().all(|&difference| difference < 1e-6));
        let [low, high] = differences(1.0);
        assert!((0.1..0.35).contains(&low), "{low}");
        assert!((0.6..1.0).contains(&high), "{high}");
    }

    /// Three seconds of a chord, driven hard into an uneven curve, after a second to settle.
    fn driven(pitches: &[u8], level: f32) -> Recording {
        let mut player = player(&Profile {
            level,
            drive: 1.0,
            offset: 0.3,
            width: 1.0,
            ..Profile::PLAIN
        });
        for &pitch in pitches {
            player.press(pitch);
        }
        player.play(1.0);
        player.play(3.0)
    }

    #[test]
    fn curve_makes_harmonics_but_no_tones_between_the_notes() {
        const A: f64 = 220.0;
        const D: f64 = 293.664_8;
        let heard = driven(&[57, 62], 0.1);
        for side in [&heard.left, &heard.right] {
            let level = |hertz| level_at(side, hertz) - level_at(side, A);
            for harmonic in [2.0 * A, 2.0 * D] {
                assert!(
                    (-24.0..-12.0).contains(&level(harmonic)),
                    "{harmonic}: {}",
                    level(harmonic)
                );
            }
            for between in [D - A, D + A, 2.0 * A - D, 2.0 * D - A] {
                assert!(level(between) < -90.0, "{between}: {}", level(between));
            }
            // The constant that an uneven curve adds is gone.
            let mean = side.iter().sum::<f32>() / side.len() as f32;
            assert!(mean.abs() < 1e-5, "{mean}");
        }
    }

    #[test]
    fn level_does_not_change_what_the_curve_does() {
        let [quiet, loud] = [0.05, 0.5].map(|level| driven(&[57], level));
        for (quiet, loud) in quiet.left.iter().zip(&loud.left) {
            assert!((quiet * 10.0 - loud).abs() < 1e-4);
        }
    }

    #[test]
    fn drive_can_fade_to_nothing_without_a_click() {
        let mut player = player(&Profile {
            drive: 1e-3,
            offset: 0.3,
            ..Profile::PLAIN
        });
        player.press(33);
        player.play(1.0);
        let before = player.play(0.5);
        let usual = before.steepest();
        player.profile.drive = 0.0;
        let across = before.then(player.play(0.1)).steepest();
        assert!(across < usual * 1.1, "{usual} {across}");
    }

    #[test]
    fn partials_of_a_plucked_note_start_together() {
        let mut player = player(&Profile {
            partials: harmonics(&[1.0; 8]),
            attack: 0.001,
            pluck: 1.0,
            ..Profile::PLAIN
        });
        player.press(33);
        let peak = player.play(3.0 / 55.0).peak() * 127.0 / 100.0;
        // Eight sines that are at zero together add up to this shortly after.
        let together = |cycle: f32| (1..=8).map(|n| (TAU * cycle * n as f32).sin()).sum::<f32>();
        let expected = (0..1000).map(|step| together(step as f32 / 1000.0));
        let expected = expected.fold(0.0, f32::max);
        assert!((peak / expected - 1.0).abs() < 0.05, "{peak} {expected}");
    }

    #[test]
    fn finger_is_heard_only_when_a_note_starts() {
        let mut without = player(&Profile {
            pluck: 1.0,
            ..Profile::PLAIN
        });
        let mut with = without.clone();
        with.profile.finger = 1.0;
        for player in [&mut without, &mut with] {
            player.press(45);
        }
        let mut finger = || {
            let (note, both) = (without.play(0.03), with.play(0.03));
            assert!(both.left == both.right, "it is in the middle");
            let apart = both.left.iter().zip(&note.left).map(|(a, b)| a - b);
            apart.fold(0.0, |peak: f32, sample| peak.max(sample.abs()))
        };
        let [first, second, third] = [(); 3].map(|()| finger());
        println!("{first} {second} {third}");
        assert!((0.1..2.0).contains(&first), "{first}");
        assert!(second < first * 0.2 && third < first * 0.02);
        for _ in 0..10 {
            finger();
        }
        assert!(finger() <= 0.0, "nothing is left of it");
    }

    #[test]
    fn breath_is_as_loud_as_what_it_surrounds_but_never_a_rumble() {
        // Power of the breath against that of the tones, in decibels.
        let breath = |pitches: &[u8]| {
            let [tones, both] = [0.0, 1.0].map(|air| {
                let mut player = player(&Profile {
                    air,
                    width: 1.0,
                    detune: 0.5,
                    ..Profile::PLAIN
                });
                for &pitch in pitches {
                    player.press(pitch);
                }
                player.play(1.0);
                player.play(10.0).left
            });
            let power =
                |samples: &mut dyn Iterator<Item = f32>| samples.map(|s| s * s).sum::<f32>();
            let alone = power(&mut both.iter().zip(&tones).map(|(both, tone)| both - tone));
            10.0 * (alone / power(&mut tones.iter().copied())).log10()
        };
        // The bands of these notes overlap. If they shared their noise, it would add up.
        for pitches in [&[69][..], &[69, 71, 72, 74]] {
            let level = breath(pitches);
            assert!(level.abs() < 1.0, "{pitches:?}: {level} dB");
        }
        let low = breath(&[33]);
        assert!(low < -20.0, "{low} dB");
    }

    #[test]
    fn curve_bends_the_breath_together_with_its_note() {
        const DRIVE: f32 = 8.0;
        let mut player = player(&Profile {
            air: 1.0,
            drive: DRIVE,
            ..Profile::PLAIN
        });
        player.press(69);
        // The curve lets nothing through that is louder than this.
        let peak = player.play(2.0).peak() * DRIVE;
        assert!((0.9..1.1).contains(&peak), "{peak}");
    }

    #[test]
    fn narrowing_moves_the_upper_partials_and_sets_in_gently() {
        // Lowest and highest level of a partial while the width of the pulse moves, next to its
        // level in the profile.
        let range = |narrowing, partial: f64| {
            let mut player = player(&Profile {
                partials: harmonics(&[1.0; 3]),
                narrowing,
                motion_time: 10.0,
                ..Profile::PLAIN
            });
            player.press(69);
            player.play(1.0);
            let hertz = settled(440.0 * partial, &player.music);
            let levels = (0..100).map(|_| player.play(0.2).amplitude(hertz) * 1.27);
            levels.fold([f32::MAX, 0.0], |[low, high], level| {
                [low.min(level), high.max(level)]
            })
        };
        for partial in [1.0, 2.0, 3.0] {
            let [low, high] = range(1.0, partial);
            if partial > 1.0 {
                assert!(low < 0.1 && high > 1.5, "{partial}: {low} to {high}");
            } else {
                assert!(low > 0.99 && high < 1.01, "{partial}: {low} to {high}");
            }
            // A pulse has no even partials when it is a square. The first step towards it takes
            // little from them.
            let [low, high] = range(0.02, partial);
            assert!(low > 0.97 && high < 1.03, "{partial}: {low} to {high}");
        }
    }

    #[test]
    fn even_narrowing_moves_partials_but_not_the_loudness() {
        /// The level of a partial and the power of the whole.
        fn measure(player: &mut Player, partial: f64) -> [f32; 2] {
            let heard = player.play(0.2);
            let power = heard.left.iter().map(|sample| sample * sample).sum();
            [heard.amplitude(440.0 * partial), power]
        }
        // Lowest and highest of both while the width of the pulse moves, against the sawtooth.
        let ranges = |narrowing, partial| {
            let mut player = player(&Profile {
                partials: harmonics(&sawtooth()),
                evenness: 1.0,
                motion_time: 10.0,
                ..Profile::PLAIN
            });
            player.press(69);
            player.play(1.0);
            let usual = measure(&mut player, partial);
            player.profile.narrowing = narrowing;
            let heard = [0; 100].map(|_| measure(&mut player, partial));
            [0, 1].map(|which| {
                let shares = heard.map(|values| values[which] / usual[which]);
                let low = shares.into_iter().fold(f32::MAX, f32::min);
                [low, shares.into_iter().fold(0.0, f32::max)]
            })
        };
        for partial in [2.0, 3.0] {
            let [[low, high], [quiet, loud]] = ranges(1.0, partial);
            assert!(low < 0.1 && high > 1.3, "{partial}: {low} to {high}");
            // Not quite the same, because the partials above the sixteenth are missing.
            assert!(quiet > 0.95 && loud < 1.05, "{quiet} to {loud}");
            // A pulse has no even partials when it is a square. The first step towards it takes
            // little from them.
            let [[low, high], _] = ranges(0.02, partial);
            assert!(low > 0.97 && high < 1.03, "{partial}: {low} to {high}");
        }
    }
}
