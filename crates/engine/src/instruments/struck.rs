//! Struck and plucked sounds: bells, and strings that ring on.
//!
//! A strike starts a handful of partials that ring on by themselves, each fading at its own rate.
//! The longest ones are close pairs of tones, which gives the slow beating of a real bell. In unison
//! they are three tones, of which the two weaker ones lean to one side each. The strike settles
//! everything about the note, so nothing that rings ever glides. Its release lets a damper fall on
//! it if the instrument has one, and otherwise changes nothing.
//!
//! The tines of an electric piano also swing in front of a pickup, which bends each note by itself.

use std::f32::consts::LN_10;

use serde::{Deserialize, Serialize};

use super::{
    Instrument, PARTIALS, Partial, Profile, Unison, quietest,
    unison::{as_loud, openness, strength_at},
};
use crate::{
    audio::{SAMPLE_RATE, StereoMut},
    chance::Chance,
    dsp::{COMPANIONS, DecayingSines, Pickup, Swells, ease},
    event::{Note, NoteId},
    harmony::{Pitch, PitchClass},
    music::Music,
};

/// Notes that may ring at full level together. One more fades out the quietest.
const RINGING: usize = 8;

/// Voices beyond [`RINGING`] for those that are fading. Only more strikes than this within
/// [`FADE`] would cut one off.
const FADING: usize = 4;

/// Seconds in which a voice fades when there are too many: long enough not to click.
const FADE: f32 = 0.1;

/// How many of the profile's partials a voice can play: the first ones.
const PLAYED: usize = 8;

/// How many of them, again the first ones, have a companion tone to beat with.
const PAIRS: usize = DecayingSines::COUNT;

/// Distance of each companion as a multiple of the profile's detune. All are different, so that
/// the partials do not sway together.
const SPREAD: [f32; PAIRS] = [0.7, 0.95, 1.25, 1.5];

/// Strength of a companion next to its partial, for beating of about 2.5 dB.
const COMPANION: f32 = 0.15;

/// The damping of partials is meant for a note at this frequency. Higher ones fade faster.
const REFERENCE: f32 = 440.0;

/// Share of its damping that a partial has at least, in the lowest notes.
const LEAST_DAMPING: f32 = 0.7;

/// How many times faster a note fades than one at 440 Hz, as strings and bells do.
pub(super) fn haste(hertz: f32) -> f32 {
    (hertz / REFERENCE).powf(0.6).max(LEAST_DAMPING)
}

/// Partials at whole multiples of the note, below it, or above this multiple keep their ratio. The
/// others are strong enough to clash, so they move to the nearest note of the harmony.
const TUNED_BELOW: f32 = 5.0;

/// Energy of a voice 100 dB below full scale.
const SILENT: f32 = 1e-10;

/// A profile's partials from their ratio, level and damping.
pub(super) const fn ringing(list: &[(f32, f32, f32)]) -> [Partial; PARTIALS] {
    let mut partials = [Partial::NONE; PARTIALS];
    let mut index = 0;
    while index < list.len() {
        let (ratio, level, damping) = list[index];
        partials[index] = Partial {
            ratio,
            level,
            damping,
        };
        index += 1;
    }
    partials
}

/// Seconds in which every note gets at least 20 dB quieter than its strike. What is left of it then
/// lies under the notes that came later.
///
/// It is the same for all pitches, although high notes fade faster. The composer chooses notes by
/// it, and the power that their damping takes is not rounded in the same way everywhere.
pub(super) fn ring_time(profile: &Profile) -> f32 {
    let mut partials = profile.partials.iter();
    let own = partials.find(|partial| (partial.ratio - 1.0).abs() < f32::EPSILON);
    let damping = own.expect("a struck note has a partial of its own").damping;
    LN_10 / (damping * LEAST_DAMPING)
}

/// The instrument.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Struck {
    voices: [Voice; RINGING + FADING],
    /// Where the sound is on its way from side to side.
    wandering: Swells,
}

/// One ringing note.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Voice {
    partials: [DecayingSines; PLAYED / DecayingSines::COUNT],
    companions: DecayingSines,
    unison: Option<Doubling>,
    /// Position in the attack, from 0 to 1, or in the fade back to 0.
    rise: f32,
    /// Change of `rise` per sample. Negative while the voice makes room for another.
    slope: f32,
    left: f32,
    right: f32,
    tine: Option<Tine>,
    /// The note while it is held, if a damper waits for its release, and what that leaves of the
    /// level with every sample.
    held: Option<(NoteId, f32)>,
}

/// How a note swings in front of a pickup.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Tine {
    pickup: Pickup,
    /// How far it is from its rest, for each unit of the level of its first partial.
    reach: f32,
}

/// The companions of a note in unison.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Doubling {
    unison: Unison,
    companions: [DecayingSines; COMPANIONS],
    /// How strong they are at the pitch of the note, which decides how loud it is.
    strength: f32,
    /// Where they are in their coming and going, from 0 to 1.
    place: f32,
    /// How far they are out at the last sample, and the gain of the main tones then.
    open: f32,
    main: f32,
}

impl Instrument for Struck {
    fn note_on(&mut self, note: Note, profile: &Profile, music: &Music) {
        let ringing = self.voices.iter_mut().filter(|voice| voice.is_ringing());
        if ringing.count() >= RINGING {
            let ringing = self.voices.iter_mut().filter(|voice| voice.is_ringing());
            if let Some(voice) = quietest(ringing, Voice::energy) {
                voice.slope = -1.0 / (FADE * music.rate.hertz() as f32);
            }
        }
        if let Some(voice) = quietest(self.voices.iter_mut(), Voice::energy) {
            *voice = Voice::strike(note, profile, music);
        }
    }

    fn note_off(&mut self, id: NoteId) {
        for voice in &mut self.voices {
            voice.release(id);
        }
    }

    fn render(&mut self, profile: &Profile, _music: &Music, mut out: StereoMut<'_>) {
        let before = self.place(profile.motion);
        self.wandering.advance(profile.motion_time, out.ticks);
        let place = [before, self.place(profile.motion)];
        for voice in &mut self.voices {
            if !voice.is_silent() {
                voice.render(place, &mut out);
            }
        }
    }

    fn is_silent(&self) -> bool {
        self.voices.iter().all(Voice::is_silent)
    }
}

impl Struck {
    /// How far the sound leans to the left, from -1 to 1.
    fn place(&self, motion: f32) -> f32 {
        motion * (2.0 * self.wandering.gain(0, 1.0) - 1.0)
    }
}

impl Voice {
    fn strike(note: Note, profile: &Profile, music: &Music) -> Self {
        let mut voice = Self {
            slope: 1.0 / (profile.attack * music.rate.hertz() as f32).max(1.0),
            ..Self::default()
        };
        (voice.left, voice.right) = place(note.pitch, profile.width);

        let key = Key::new(note, profile.tolerance);
        let fundamental = key.tuned(music.frequency(note.pitch));
        let main = music.in_step(fundamental) as f32;
        let strength = note.velocity.gain();
        // A softer strike is darker, as with a real mallet.
        let mallet = profile.filter(strength.log2() / 2.0);
        let level = profile.level * strength;
        let haste = haste(main);

        let unison = profile.unison;
        voice.unison = (unison.amount > 0.0).then(|| Doubling::new(unison, main));

        // In front of a pickup, the second harmonic of a tone is half a cycle away from the tone of the
        // note an octave above. Half a cycle later, both start alike.
        let later = if profile.drive > 0.0 { 0.5 } else { 0.0 };

        let ratios = settled_ratios(&profile.partials, haste, note.pitch, music);
        for (index, (partial, ratio)) in profile.partials.iter().zip(ratios).enumerate() {
            let damping = partial.damping * haste;
            let frequency = music.in_step(fundamental * ratio);
            if partial.level <= 0.0 || frequency > music.rate.highest_partial().into() {
                continue;
            }
            // Measured against the note itself, so that neither high nor dark notes are quieter.
            let excited = (mallet.gain(frequency as f32) / mallet.gain(main)).min(1.0);
            let level = level * partial.level * excited;
            let cycle = (music.cycle(frequency) + later).fract();
            voice.partials[index / DecayingSines::COUNT].start(
                cycle,
                index % DecayingSines::COUNT,
                frequency,
                level,
                damping,
                music.rate,
            );
            if let Some(spread) = SPREAD.get(index) {
                let apart = f64::from(profile.detune * spread);
                let alone = level * COMPANION * (1.0 - unison.amount);
                voice
                    .companions
                    .start(cycle, index, frequency + apart, alone, damping, music.rate);
                if let Some(doubling) = &mut voice.unison {
                    let tones = &mut doubling.companions;
                    let chance = Chance::new(note.id.0);
                    for ((tones, purpose), apart) in
                        tones.iter_mut().zip(["sharp", "flat"]).zip([apart, -apart])
                    {
                        // Around a quarter of a cycle ahead of the main tone or behind it. Closer
                        // to it or to its opposite, they would make some strikes much louder than
                        // others.
                        let draw = chance.draw(note.element, index as u64, purpose);
                        let anywhere = draw as f64 / u64::MAX as f64 * 2.0;
                        let ahead = 0.125 + anywhere.fract() / 4.0 + anywhere.floor() / 2.0;
                        tones.start(
                            (cycle + ahead).fract(),
                            index,
                            frequency + apart,
                            level * strength_at(frequency as f32),
                            damping,
                            music.rate,
                        );
                    }
                }
            }
        }
        if profile.drive > 0.0 {
            voice.tine = Some(Tine {
                pickup: Pickup::new(profile.offset * key.rest),
                reach: swing(main, strength, profile) * key.swing / level,
            });
        }
        if profile.damper > 0.0 {
            let decay = (-profile.damper * haste / music.rate.hertz() as f32).exp();
            voice.held = Some((note.id, decay));
        }
        voice
    }

    /// Lets the damper fall if this is the voice's note.
    fn release(&mut self, id: NoteId) {
        if let Some((_, decay)) = self.held.take_if(|(held, _)| *held == id) {
            let doubling = self
                .unison
                .iter_mut()
                .flat_map(|unison| &mut unison.companions);
            let tones = self.partials.iter_mut().chain([&mut self.companions]);
            tones.chain(doubling).for_each(|tones| tones.damp(decay));
        }
    }

    /// Adds the note to `out` while it leans from one place to another, as in [`Struck::place`].
    fn render(&mut self, place: [f32; 2], out: &mut StereoMut<'_>) {
        let Self {
            partials: [mut low, mut high],
            mut companions,
            unison: mut doubling,
            mut rise,
            slope,
            left: left_gain,
            right: right_gain,
            tine,
            held: _,
        } = *self;
        let mut level = 1.0;
        let [mut lean, end] = place.map(|place| place * left_gain.min(right_gain));
        let step = (end - lean) / out.left.len() as f32;
        let steps = doubling
            .as_mut()
            .map(|doubling| doubling.advance(out.ticks, out.left.len()));
        for (left, right) in out.left.iter_mut().zip(out.right.iter_mut()) {
            low.advance();
            high.advance();
            companions.advance();
            if rise < 1.0 || slope < 0.0 {
                rise = (rise + slope).clamp(0.0, 1.0);
                level = ease(rise);
            }
            // The companions are a quarter turn apart in the two ears, so that each ear hears the
            // beating at another moment.
            let mut main = low.sample() + high.sample();
            let mut side = 0.0;
            if let (Some(doubling), Some(steps)) = (&mut doubling, &steps) {
                [main, side] = doubling.next(main, steps);
            }
            // The partials are speeds. A tine is a quarter of a cycle behind its speed, and all
            // partials but the first one move it too little to matter.
            let bend = tine.map_or(1.0, |Tine { pickup, reach }| {
                pickup.bend(-low.first_ahead() * level * reach)
            });
            // What one side gets the other one loses, so that a single speaker plays the same.
            lean += step;
            let leaning = main * lean;
            let level = level * bend;
            *left += ((main + side + companions.sample()) * left_gain + leaning) * level;
            *right += ((main - side + companions.sample_ahead()) * right_gain - leaning) * level;
        }
        self.partials = [low, high];
        self.companions = companions;
        if let Some(doubling) = &mut doubling {
            doubling
                .companions
                .iter_mut()
                .for_each(DecayingSines::settle);
        }
        self.unison = doubling;
        self.partials.iter_mut().for_each(DecayingSines::settle);
        self.companions.settle();
        self.rise = rise;
        if self.is_silent() || rise <= 0.0 {
            *self = Self::default();
        }
    }

    /// How strongly the note rings, without its attack or fade: a new note counts in full.
    fn energy(&self) -> f32 {
        let partials: f32 = self.partials.iter().map(DecayingSines::energy).sum();
        partials + self.companions.energy()
    }

    fn is_silent(&self) -> bool {
        self.energy() < SILENT
    }

    fn is_ringing(&self) -> bool {
        self.slope >= 0.0 && !self.is_silent()
    }
}

/// How a [`Doubling`] changes with each sample of a stretch.
struct Steps {
    open: f32,
    main: f32,
    shares: [[f32; 2]; COMPANIONS],
}

impl Doubling {
    fn new(unison: Unison, hertz: f32) -> Self {
        let mut new = Self {
            unison,
            companions: Default::default(),
            strength: strength_at(hertz),
            place: 0.0,
            open: openness(0.0),
            main: 1.0,
        };
        new.main = new.gain(new.open);
        new
    }

    /// The gain of the main tones that keeps the note as loud as it is without companions.
    fn gain(&self, open: f32) -> f32 {
        let companions = self.unison.companions(0.0, self.strength * open, 1.0);
        as_loud(&companions)
    }

    /// Moves on by a stretch, from whose start the steps lead to its end.
    fn advance(&mut self, ticks: usize, samples: usize) -> Steps {
        self.place = self
            .unison
            .later(self.place, ticks as f32 / SAMPLE_RATE as f32);
        let open = openness(self.place);
        let main = self.gain(open);
        Steps {
            open: (open - self.open) / samples as f32,
            main: (main - self.main) / samples as f32,
            shares: self.unison.companions(0.0, 1.0, 1.0),
        }
    }

    /// The next sample of a sound with its companions: what both sides have in common, and what is
    /// added to the left and taken from the right.
    #[inline]
    fn next(&mut self, main: f32, steps: &Steps) -> [f32; 2] {
        self.open += steps.open;
        self.main += steps.main;
        let mut heard = [main, 0.0];
        for (tones, shares) in self.companions.iter_mut().zip(&steps.shares) {
            tones.advance();
            let sample = tones.sample() * self.open;
            heard[0] += sample * shares[0];
            heard[1] += sample * shares[1];
        }
        heard.map(|sample| sample * self.main)
    }
}

/// How a key differs from the others, because no two tines are set up alike. It is always the same.
struct Key {
    /// In octaves.
    pitch: f64,
    rest: f32,
    swing: f32,
}

impl Key {
    fn new(note: Note, tolerance: f32) -> Self {
        let draw = |purpose| {
            let draw = Chance::new(0).draw(note.element, note.pitch.0.into(), purpose);
            tolerance * (2.0 * (draw as f64 / u64::MAX as f64) as f32 - 1.0)
        };
        Self {
            pitch: f64::from(draw("tuning") * 3.0 / 1200.0),
            rest: (0.35 * draw("rest")).exp2(),
            swing: (0.35 * draw("swing")).exp2(),
        }
    }

    /// The frequency of the key instead of the exact one. It is so close that notes that share a
    /// harmonic beat at less than once a second.
    fn tuned(&self, hertz: f64) -> f64 {
        const MOST: f64 = 0.35;
        hertz + (hertz * (self.pitch.exp2() - 1.0)).clamp(-MOST, MOST)
    }
}

/// How far a tine swings, in units of the pickup's field.
///
/// The same stroke gives every tine about the same speed, so a low one swings further. The lowest
/// have pickups that are further away.
fn swing(hertz: f32, strength: f32, profile: &Profile) -> f32 {
    /// Octaves between the darkest and the brightest setting.
    const BRIGHTNESS: f32 = 1.2;
    let further = (REFERENCE / hertz).min(2.5);
    let open = ((profile.brightness - 0.5) * BRIGHTNESS).exp2();
    // The composer uses only the upper third of the strengths. The square sets them further apart.
    profile.drive * strength * strength * further * open
}

/// The ratios that the partials have in a note struck now, whose partials fade as many times faster
/// as `haste` says.
///
/// Those that keep theirs come first, so that the others stay clear of them in any order. Halfway
/// from Rubbed glass to Singing bowl, a partial that moves to a fifth comes before an exact third
/// harmonic.
fn settled_ratios(
    partials: &[Partial; PARTIALS],
    haste: f32,
    note: Pitch,
    music: &Music,
) -> [f64; PLAYED] {
    let keeps = |ratio: f32| !(1.0..=TUNED_BELOW).contains(&ratio) || ratio.fract() == 0.0;
    let mut ratios = [0.0; PLAYED];
    for (settled, partial) in ratios.iter_mut().zip(partials) {
        if keeps(partial.ratio) {
            *settled = f64::from(partial.ratio);
        }
    }
    for (index, partial) in partials[..PLAYED].iter().enumerate() {
        if !keeps(partial.ratio) {
            ratios[index] = settled_ratio(partial, partial.damping * haste, &ratios, note, music);
        }
    }
    ratios
}

/// The ratio of a partial that moves to a note of the harmony. `others` are those of the partials
/// that have theirs, and 0 in the other places.
///
/// It never changes afterwards, so a partial that rings into the next chord has to suit both.
fn settled_ratio(
    partial: &Partial,
    damping: f32,
    others: &[f64],
    note: Pitch,
    music: &Music,
) -> f64 {
    let ratio = f64::from(partial.ratio);
    // By then it has faded by 30 dB and no longer clashes.
    let faded = music.transport.time() + (3.45 / damping * SAMPLE_RATE as f32) as u64;
    let harmony = &music.harmony;
    let fits = |class: PitchClass| {
        let now = harmony.chord.tones.contains(class);
        let next = faded <= harmony.chord_ends || harmony.next.tones.contains(class);
        class == note.class() || now && next
    };
    let semitones = |a: f64, b: f64| ((a / b).log2() * 12.0).abs();
    // Two partials closer than a minor third sound rough together, and almost equal ones tremble.
    let smooth = |candidate: f64| {
        let mut distances = others.iter().map(|&other| semitones(candidate, other));
        distances.all(|distance| !(0.001..2.9).contains(&distance))
    };
    let fundamental = music.frequency(note);
    (note.0..=127)
        .map(Pitch)
        .filter(|pitch| fits(pitch.class()))
        .map(|pitch| music.frequency(pitch) / fundamental)
        .filter(|&candidate| smooth(candidate))
        .min_by(|&a, &b| semitones(a, ratio).total_cmp(&semitones(b, ratio)))
        .unwrap_or(1.0)
}

/// Left and right gain of a note. Like bells on a stand, each note name has its own place, and
/// neighbours are far apart. At full width the outermost ones are at the sides.
fn place(pitch: Pitch, width: f32) -> (f32, f32) {
    let place = f32::from(pitch.0 % 12 * 5 % 12) / 5.5 - 1.0;
    ((1.0 - place * width).sqrt(), (1.0 + place * width).sqrt())
}

#[cfg(test)]
mod tests {
    use std::iter;

    use super::{super::InstrumentId, *};
    use crate::{
        element::Element,
        harmony::Chord,
        instruments::{AnyInstrument, testing::Player},
        test_sound::{Recording, each},
        time::SampleTime,
    };

    /// The instruments of this method.
    fn all() -> impl Iterator<Item = InstrumentId> {
        let every = InstrumentId::ALL.into_iter();
        every.filter(|id| matches!(id.build(), AnyInstrument::Struck(_)))
    }

    const D4: u8 = 62;

    fn chord(intervals: &[u8]) -> Chord {
        Chord::new(PitchClass::D, intervals)
    }

    /// A player in a harmony that lasts, with a chord on D.
    fn player(id: InstrumentId, intervals: &[u8]) -> Player {
        let mut player = Player::new(id);
        player.music.harmony.chord = chord(intervals);
        player.music.harmony.next = chord(intervals);
        player.music.harmony.chord_ends = SampleTime(u64::MAX);
        player
    }

    fn hertz(pitch: u8) -> f64 {
        let music = Music::default();
        music.in_step(music.frequency(Pitch(pitch)))
    }

    fn decibels(ratio: f32) -> f32 {
        20.0 * ratio.log10()
    }

    /// Seconds in which one frequency would fade by 60 dB, from two stretches of a recording.
    fn ring(player: &mut Player, hertz: f64) -> f32 {
        let first = player.play(0.5).amplitude(hertz);
        let second = player.play(0.5).amplitude(hertz);
        60.0 * 0.5 / decibels(first / second)
    }

    #[test]
    fn strike_plays_its_note() {
        each(all(), |id| {
            let mut player = player(id, &[3, 7]);
            assert!(player.is_silent());
            player.strike(D4, 100);
            let heard = player.play(1.0);
            let main = heard.amplitude(hertz(D4));
            assert!(main > 0.03, "{id:?}: {main}");
            assert!(main > 10.0 * heard.amplitude(hertz(D4) * 1.1), "{id:?}");
            assert!(!player.is_silent());
        });
    }

    #[test]
    fn every_note_is_20_db_quieter_after_its_ring() {
        each(all(), |id| {
            let ring = ring_time(&id.definition().profile);
            for pitch in [60, 67, 79, 86] {
                let mut player = player(id, &[3, 7]);
                player.strike(pitch, 100);
                let strike = player.play(0.3).peak();
                player.play(ring - 0.3);
                let fall = decibels(player.play(0.3).peak() / strike);
                println!("{id:?} {pitch}: {fall:.1} dB after {ring:.2} s");
                assert!(fall < -20.0, "{id:?} {pitch}: {fall}");
                // Waiting much longer than needed would make notes rare.
                assert!(pitch > 67 || fall > -32.0, "{id:?} {pitch}: {fall}");
            }
        });
    }

    #[test]
    fn lowest_and_strongest_note_rings_out_within_a_minute() {
        each(all(), |id| {
            let mut player = player(id, &[3, 7]);
            player.strike(36, 127);
            player.release(36);
            let mut last = 0.0;
            for _ in 0..60 {
                let peak = player.play(1.0).peak();
                last = if peak > 0.0 { peak } else { last };
            }
            assert!(last < 1e-4, "{id:?} is cut off at {last}");
            assert!(player.is_silent(), "{id:?}");
            assert!(player.play(0.1).peak() <= 0.0, "{id:?}");
        });
    }

    #[test]
    fn ringing_note_does_not_tremble() {
        each(all(), |id| {
            let mut player = player(id, &[4, 7]);
            player.strike(D4, 100);
            player.play(0.2);
            // The even fading is taken out first.
            let mut heard = player.play(4.0);
            let (first, last) = (
                heard.between(0.0, 0.5).peak(),
                heard.between(3.5, 4.0).peak(),
            );
            let rate = (first / last).ln() / 3.5 / SAMPLE_RATE as f32;
            for (index, sample) in heard.left.iter_mut().enumerate() {
                *sample *= (rate * index as f32).exp();
            }
            let depth = heard.tremble();
            assert!(depth < 0.05, "{id:?}: {depth}");
        });
    }

    #[test]
    fn bell_never_turns_into_a_bare_sine_while_it_is_heard() {
        let bells = all().filter(|id| id.definition().element == Element::Bells);
        each(bells, |id| {
            let mut player = player(id, &[3, 7]);
            player.strike(69, 100);
            let strike = player.play(0.3).peak();
            player.play(0.7);
            let heard = player.play(0.5);
            // Rosewood is gone by then.
            if decibels(heard.peak() / strike) < -15.0 {
                return;
            }
            let note = heard.amplitude(hertz(69));
            // Nearly all of them lie on notes of the keyboard.
            let overtones = (70..=108).map(|pitch| heard.amplitude(hertz(pitch)));
            let share = decibels(overtones.fold(0.0, f32::hypot) / note);
            println!("{id:?}: {share:.1} dB");
            assert!(share > -26.0, "{id:?}: {share} dB");
        });
    }

    #[test]
    fn release_changes_nothing() {
        let play = |release: bool| {
            let mut player = player(InstrumentId::Bronze, &[3, 7]);
            player.strike(D4, 100);
            player.play(0.5);
            if release {
                player.release(D4);
            }
            player.play(1.0)
        };
        assert_eq!(play(true), play(false));
    }

    #[test]
    fn keys_are_tuned_a_little_apart_and_always_in_the_same_way() {
        use std::f64::consts::TAU;
        // Low notes, which no echo pulls to frequencies of its own.
        let keys = 48..60;
        let hertz_apart = |pitch: u8, take: u32| {
            let mut player = player(InstrumentId::ElectricPiano, &[3, 7]);
            player.take = take;
            // Nothing sets the keys apart but their tuning.
            player.profile.tolerance = 1.0;
            player.profile.detune = 0.0;
            player.profile.drive = 0.0;
            player.strike(pitch, 100);
            player.play(0.5);
            let heard = player.play(1.5).left;
            // How far the sound runs ahead of the exact tone within a second, in cycles.
            let phase = |start: usize| {
                let part = heard[start..].iter().take(SAMPLE_RATE as usize / 2);
                let turn = TAU * hertz(pitch) / f64::from(SAMPLE_RATE);
                let sums = part.enumerate().fold([0.0; 2], |[a, b], (index, &sample)| {
                    let (sin, cos) = (turn * (start + index) as f64).sin_cos();
                    [a + f64::from(sample) * sin, b + f64::from(sample) * cos]
                });
                sums[1].atan2(sums[0]) / TAU
            };
            let ahead = phase(SAMPLE_RATE as usize) - phase(0);
            ahead - ahead.round()
        };
        let apart: Vec<_> = keys.clone().map(|pitch| hertz_apart(pitch, 0)).collect();
        println!("{apart:.2?} Hz");
        for (pitch, &apart) in keys.zip(&apart) {
            let cents = 1200.0 * (apart / hertz(pitch) + 1.0).log2();
            assert!(cents.abs() < 3.1 && apart.abs() < 0.36, "{pitch}: {apart}");
            assert!((hertz_apart(pitch, 1) - apart).abs() < 0.01, "{pitch}");
        }
        let [low, high] = [f64::min, f64::max].map(|pick| apart.iter().copied().fold(0.0, pick));
        assert!(low < -0.1 && high > 0.1, "{apart:?}");
    }

    #[test]
    fn high_notes_and_high_partials_ring_shorter() {
        let ring = |pitch: u8, ratio: f64| {
            let mut player = player(InstrumentId::SoftPluck, &[3, 7]);
            player.profile.detune = 0.0;
            player.strike(pitch, 100);
            player.play(0.1);
            ring(&mut player, hertz(pitch) * ratio)
        };
        let low = ring(69, 1.0);
        assert!((low - 6.91 / 2.0).abs() < 0.3, "{low}");
        let octave_up = ring(81, 1.0);
        assert!((0.6..0.7).contains(&(octave_up / low)), "{octave_up}");
        let harmonic = ring(69, 2.0);
        assert!((0.5..0.6).contains(&(harmonic / low)), "{harmonic}");
    }

    #[test]
    fn attack_is_soft_and_clear_of_alert_sounds() {
        each(all(), |id| {
            for pitch in [60, 72, 84] {
                let mut player = player(id, &[3, 7, 10]);
                player.strike(pitch, 100);
                let mut onset = player.play(0.1);
                let share = onset.share(2000.0, 4000.0);
                assert!(share < -16.0, "{id:?} at {pitch}: {share} dB");
                let peak = onset.peak();
                let rest = player.play(0.1).peak();
                assert!(peak < rest * 1.4, "{id:?} at {pitch}: a spike");
                onset.left.truncate(96);
                onset.right.truncate(96);
                assert!(onset.peak() < peak * 0.1, "{id:?} at {pitch}");
            }
        });
    }

    #[test]
    fn harmony_decides_the_third_of_a_bell() {
        let thirds = |now: &[u8], next: &[u8], seconds_left: u64| {
            let mut player = player(InstrumentId::Bronze, now);
            player.music.harmony.next = chord(next);
            player.music.harmony.chord_ends = SampleTime(seconds_left * u64::from(SAMPLE_RATE));
            player.strike(D4, 100);
            let heard = player.play(1.0);
            [3, 4, 5].map(|third| heard.amplitude(hertz(D4 + third)) > 0.005)
        };
        let (minor, major): (&[u8], &[u8]) = (&[3, 7], &[4, 7]);
        assert_eq!(thirds(minor, minor, 0), [true, false, false]);
        assert_eq!(thirds(major, major, 0), [false, true, false]);
        assert_eq!(thirds(&[5, 7], &[5, 7], 0), [false, false, true]);
        assert_eq!(thirds(major, minor, 60), [false, true, false]);
        assert_eq!(thirds(major, minor, 2), [false, false, false]);
    }

    #[test]
    fn partials_never_clash_or_tremble() {
        let chords: [&[u8]; 6] = [&[], &[3, 7], &[4, 7, 11], &[2, 7], &[5, 7, 10], &[3, 6, 9]];
        // Every one, and what it is on the way to those that it can turn into. The way back is
        // another one, because partials give way to each other in turn.
        let ways = all().flat_map(|id| {
            let others = all().filter(move |&other| id != other && id.resembles(other));
            let ways = others.flat_map(move |other| [0.25, 0.5, 0.75].map(|way| (id, other, way)));
            iter::once((id, id, 0.0)).chain(ways)
        });
        each(ways, |(id, other, way)| {
            let profile = id.definition().profile;
            let profile = profile.blend(&other.definition().profile, way);
            for (tones, pitch) in chords.iter().flat_map(|c| (48..96).map(move |p| (c, p))) {
                let music = player(id, tones).music;
                let haste = haste(hertz(pitch) as f32);
                let ratios = settled_ratios(&profile.partials, haste, Pitch(pitch), &music);
                let heard = ratios.into_iter().zip(&profile.partials);
                let heard = heard.filter(|(_, partial)| partial.is_heard());
                let ratios: Vec<_> = heard.map(|(ratio, _)| ratio).collect();
                for (index, a) in ratios.iter().enumerate() {
                    for b in &ratios[..index] {
                        let distance = (hertz(pitch) * (a - b)).abs();
                        let fused = distance < 1e-6;
                        assert!(
                            fused || distance > 15.0,
                            "{id:?} to {other:?} at {way}, {tones:?} {pitch}: {a} {b}"
                        );
                    }
                }
            }
            let sway = profile.detune * SPREAD[PAIRS - 1];
            assert!(sway < 1.0, "{id:?}: {sway} Hz");
        });
    }

    #[test]
    fn ringing_note_sways_a_little_and_not_in_both_ears_at_once() {
        let mut player = player(InstrumentId::SoftPluck, &[3, 7]);
        player.profile.partials = ringing(&[(1.0, 1.0, 0.0)]);
        player.profile.detune = 0.5 / SPREAD[0];
        player.strike(D4, 100);
        player.play(0.5);
        let parts: Vec<_> = (0..20).map(|_| player.play(0.1)).collect();
        let sway = |side: fn(&Recording) -> f32| {
            let levels: Vec<_> = parts.iter().map(side).collect();
            let loudest = (0..20).max_by(|&a, &b| levels[a].total_cmp(&levels[b]));
            let quietest = levels.iter().copied().fold(f32::MAX, f32::min);
            let loudest = loudest.expect("there are levels");
            (loudest, decibels(levels[loudest] / quietest))
        };
        let (left, left_depth) = sway(|heard| heard.amplitude(hertz(D4)));
        let (right, right_depth) = sway(|heard| heard.swapped().amplitude(hertz(D4)));
        assert!((1.5..3.0).contains(&left_depth), "{left_depth} dB");
        assert!((1.5..3.0).contains(&right_depth), "{right_depth} dB");
        // A sway lasts 20 parts, and a quarter of it 5.
        let apart = left.abs_diff(right);
        assert!(
            (4..=6).contains(&apart) || (14..=16).contains(&apart),
            "{apart}"
        );
    }

    #[test]
    fn note_names_have_their_own_places_within_the_width() {
        let mut positions: Vec<_> = (60..72)
            .map(|pitch| {
                let (left, right) = place(Pitch(pitch), 0.4);
                assert!(
                    (left * left + right * right - 2.0).abs() < 1e-5,
                    "even power"
                );
                assert_eq!((left, right), place(Pitch(pitch + 12), 0.4));
                (right * right - left * left) / 2.0
            })
            .collect();
        for neighbours in positions.windows(2) {
            assert!(
                (neighbours[0] - neighbours[1]).abs() > 0.25,
                "{positions:?}"
            );
        }
        positions.sort_by(f32::total_cmp);
        assert!((positions[0] + 0.4).abs() < 1e-5 && (positions[11] - 0.4).abs() < 1e-5);
        assert!(
            positions.windows(2).all(|w| w[1] - w[0] > 0.05),
            "{positions:?}"
        );

        // The outermost places.
        for pitch in [60, 67] {
            let mut player = player(InstrumentId::SmallGlass, &[3, 7]);
            player.strike(pitch, 100);
            let heard = player.play(0.5);
            let balance = heard.swapped().amplitude(hertz(pitch)) / heard.amplitude(hertz(pitch));
            let (left, right) = place(Pitch(pitch), 0.4);
            let error = balance / (right / left) - 1.0;
            assert!(error.abs() < 0.2, "{pitch}: {balance}");
        }
    }

    #[test]
    fn deep_and_high_partials_keep_their_ratio() {
        let heard = |id, ratio: f64| {
            let mut player = player(id, &[4, 7]);
            player.profile.brightness = 1.0;
            player.strike(D4, 100);
            player.play(0.5).amplitude(hertz(D4) * ratio)
        };
        assert!(heard(InstrumentId::Bronze, 0.5) > 0.03);
        assert!(heard(InstrumentId::SmallGlass, f64::from(6.63_f32)) > 0.003);
        assert!(heard(InstrumentId::SoftPluck, 3.0) > 0.01);
    }

    #[test]
    fn partials_too_high_to_play_are_left_out() {
        let mut player = player(InstrumentId::SmallGlass, &[3, 7]);
        player.profile.cutoff = 20_000.0;
        player.strike(110, 100);
        let folded = 48_000.0 - hertz(110) * f64::from(6.63_f32);
        assert!(player.play(0.5).amplitude(folded) < 1e-5);
    }

    #[test]
    fn brightness_and_pitch_hardly_change_the_level() {
        let strength = |id, pitch: u8, brightness: f32| {
            let mut player = player(id, &[3, 7]);
            player.profile.brightness = brightness;
            player.strike(pitch, 100);
            player.play(0.3).peak()
        };
        each(all(), |id| {
            let medium = strength(id, 72, 0.5);
            for (pitch, brightness) in [(72, 0.0), (72, 1.0), (60, 0.5), (84, 0.5)] {
                let change = decibels(strength(id, pitch, brightness) / medium);
                assert!(
                    change.abs() < 4.0,
                    "{id:?} {pitch} {brightness}: {change} dB"
                );
            }
        });
    }

    #[test]
    fn brightness_and_strength_open_the_sound() {
        let upper = |brightness: f32, velocity: u8| {
            let mut player = player(InstrumentId::SmallGlass, &[3, 7]);
            player.profile.brightness = brightness;
            player.strike(74, velocity);
            let heard = player.play(0.5);
            heard.amplitude(hertz(98)) / heard.amplitude(hertz(74))
        };
        let medium = upper(0.5, 100);
        assert!(upper(0.0, 100) < medium * 0.6);
        assert!(upper(1.0, 100) > medium * 1.5);
        let soft = upper(0.5, 70) / medium;
        assert!((0.6..0.9).contains(&soft), "{soft}");
    }

    #[test]
    fn extra_notes_fade_out_the_quietest_without_a_click() {
        let mut player = player(InstrumentId::SmallGlass, &[]);
        // The first two are far weaker than the rest.
        for (index, pitch) in [60, 65, 71, 73, 75, 77, 79, 81].into_iter().enumerate() {
            player.strike(pitch, if index < 2 { 20 } else { 100 });
            player.play(0.2);
        }
        let mut undisturbed = player.clone();
        undisturbed.play(0.3);
        let expected = undisturbed.play(0.3);
        for pitch in [60, 65] {
            assert!(expected.amplitude(hertz(pitch)) > 0.001, "{pitch}");
        }

        let before = player.clone().play(0.3);
        player.strike(49, 60);
        player.strike(56, 60);
        let during = player.play(0.3);
        assert!(during.sharpest_bend() < before.sharpest_bend() * 1.1);
        let after = player.play(0.3);
        for pitch in [60, 65] {
            assert!(after.amplitude(hertz(pitch)) < 1e-4, "{pitch}");
        }
        for pitch in [71, 73, 75, 77, 79, 81] {
            // Within 0.3 seconds, a little of the tones that come and go is heard at these as well.
            let kept = after.amplitude(hertz(pitch)) / expected.amplitude(hertz(pitch));
            assert!((0.97..1.03).contains(&kept), "{pitch}: {kept}");
        }
    }

    #[test]
    fn many_quick_strikes_do_not_click_or_pile_up() {
        let mut player = player(InstrumentId::Bronze, &[3, 7]);
        let mut heard = Recording::default();
        for index in 0..60 {
            player.strike(60 + (index * 7 % 12) as u8, 100);
            heard = heard.then(player.play(0.03));
        }
        assert!(heard.peak() < 2.5, "{}", heard.peak());
        let mut single = Player::new(InstrumentId::Bronze);
        single.strike(71, 100);
        let bend = single.play(0.5).sharpest_bend();
        assert!(heard.sharpest_bend() < bend * 8.0);

        player.play(0.2);
        let AnyInstrument::Struck(struck) = &player.instrument else {
            panic!("bells are struck");
        };
        let sounding = struck.voices.iter().filter(|voice| !voice.is_silent());
        assert_eq!(sounding.count(), RINGING, "faded voices are free again");
    }

    #[test]
    fn extreme_notes_and_settings_stay_in_bounds() {
        each(all(), |id| {
            for (pitch, velocity, brightness) in [(0, 127, 1.0), (127, 127, 1.0), (127, 1, 0.0)] {
                let mut player = player(id, &[3, 7]);
                player.profile.brightness = brightness;
                player.strike(pitch, velocity);
                let peak = player.play(2.0).peak();
                assert!(peak.is_finite() && peak < 1.5, "{id:?} {pitch}: {peak}");
            }
        });
    }
}
