//! Muted percussion: kits of drums and cymbals, all dark and soft.
//!
//! In some kits the low drum and the tap are struck, and tuned to the root of the chord so that
//! they blend with the bass. In others they have no pitch: a kick that falls too quickly for one,
//! and a tick of noise. The brush, the hats and the cymbals are noise in every kit.
//!
//! Each stroke fades by itself, so its release changes nothing. Only the reverse crash swells for as
//! long as its note is held.

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use super::{
    Definition, Drift, Instrument, PARTIALS, Partial, Profile, held_note::HeldNote, noise::step,
    struck::Struck,
};
use crate::{
    audio::{Rate, SAMPLE_RATE, StereoMut},
    chance::Chance,
    dsp::{LowPasses, WhiteNoise, ease, spread},
    element::Element,
    event::{Note, NoteId},
    harmony::Pitch,
    music::Music,
};

/// Felt mallets on a large drum, with muted wood for the tap.
pub(super) const FELT_DRUMS: Definition = Definition {
    element: Element::Percussion,
    profile: Profile {
        level: 0.185,
        attack: 0.014,
        // How long the brush takes to fade.
        release: 0.8,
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
        echo_send: ECHO_SEND,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// Fingers on a small drum: the heel of the hand for the thud, the edge of the skin for the tap.
pub(super) const HAND_DRUMS: Definition = Definition {
    element: Element::Percussion,
    profile: Profile {
        level: 0.205,
        attack: 0.01,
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
        echo_send: ECHO_SEND,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// Paper and a padded beater: nothing in it has a pitch.
pub(super) const PAPER_DRUMS: Definition = Definition {
    element: Element::Percussion,
    profile: Profile {
        level: 0.19,
        attack: 0.006,
        release: 0.7,
        partials: [Partial::NONE; PARTIALS],
        cutoff: 800.0,
        width: 0.5,
        reverb_send: 0.3,
        echo_send: ECHO_SEND,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// The padded beater with a small block of wood, which is tuned, for the tap.
pub(super) const WOOD_DRUMS: Definition = Definition {
    element: Element::Percussion,
    profile: Profile {
        level: 0.19,
        attack: 0.008,
        release: 0.8,
        partials: kit(&[], &[(1.0, 0.75, 38.0), (2.4, 0.4, 55.0)]),
        cutoff: 750.0,
        width: 0.45,
        reverb_send: 0.4,
        echo_send: ECHO_SEND,
        ..Profile::PLAIN
    },
    drift: DRIFT,
    effects: &[],
};

/// What a stroke that is meant to echo sends. The others send a small part of it, [`HARDLY`].
const ECHO_SEND: f32 = 0.58;
const HARDLY: f32 = 0.08;

const DRIFT: Drift = Drift {
    attack: 0.4,
    release: 0.4,
    cutoff: 0.4,
    echo_send: 0.5,
    ..Drift::NONE
};

/// How many partials of the profile describe the low drum, which is a kick if they are silent. The
/// others are for the tap, which is a tick of noise without them.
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

/// One drum or cymbal of a kit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) enum Drum {
    /// The low drum: round and tuned, or a kick.
    Thud,
    /// Short and higher.
    Tap,
    /// A very short, dark tick.
    Hat,
    /// The same, played into the short echoes.
    EchoingHat,
    /// A long, soft wash.
    Crash,
    /// A stroke of noise with a soft tail.
    Brush,
    /// A wash that swells until its note ends.
    ReverseCrash,
}

impl Drum {
    /// Every one, from the lowest note up.
    const ALL: [Self; 7] = [
        Self::Thud,
        Self::Tap,
        Self::Hat,
        Self::EchoingHat,
        Self::Crash,
        Self::Brush,
        Self::ReverseCrash,
    ];

    /// The note that plays it: the key of the most similar sound in General MIDI, so that a MIDI
    /// file makes sense in other programs.
    pub(crate) const fn pitch(self) -> Pitch {
        Pitch(match self {
            // Bass drum.
            Self::Thud => 36,
            // Side stick.
            Self::Tap => 37,
            // Closed hi-hat.
            Self::Hat => 42,
            // Pedal hi-hat.
            Self::EchoingHat => 44,
            // Crash cymbal.
            Self::Crash => 49,
            // Cabasa.
            Self::Brush => 69,
            // There is none, and an ordinary crash would come too early. This key is not in use, so
            // that other programs leave it out.
            Self::ReverseCrash => 88,
        })
    }

    const fn is_cymbal(self) -> bool {
        matches!(self, Self::Crash | Self::ReverseCrash)
    }

    /// What a note plays. A note that is not in the kit plays the nearest one.
    fn of(pitch: Pitch) -> Self {
        Self::ALL
            .into_iter()
            .min_by_key(|drum| drum.pitch().0.abs_diff(pitch.0))
            .expect("a kit has drums")
    }
}

/// The instrument.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Drums {
    struck: Struck,
    kick: Kick,
    /// One for each of [`NOISES`].
    noises: [NoiseDrum; NOISES.len()],
    reverse: ReverseCrash,
    /// Whether the last stroke was meant to echo. Cymbals do not count: they ring under the others.
    echoes: bool,
}

impl Drums {
    fn strike(
        &mut self,
        partials: &[Partial],
        lowest: Pitch,
        note: Note,
        kit: &Profile,
        music: &Music,
    ) {
        let mut drum = Profile {
            partials: [Partial::NONE; PARTIALS],
            // A drum stays in its place whatever note it is tuned to.
            width: 0.0,
            ..*kit
        };
        drum.partials[..partials.len()].copy_from_slice(partials);
        let pitch = music.harmony.chord.root.at_or_above(lowest);
        self.struck.note_on(Note { pitch, ..note }, &drum, music);
    }

    fn sweep(&mut self, noise: usize, note: Note, profile: &Profile) {
        self.noises[noise].start(note, profile, &NOISES[noise]);
    }
}

impl Instrument for Drums {
    fn note_on(&mut self, note: Note, profile: &Profile, music: &Music) {
        let (thud, tap) = profile.partials.split_at(OF_THE_THUD);
        let is_tuned = |partials: &[Partial]| partials.iter().any(|partial| partial.level > 0.0);
        let drum = Drum::of(note.pitch);
        match drum {
            Drum::Thud if is_tuned(thud) => self.strike(thud, LOWEST_THUD, note, profile, music),
            Drum::Thud => {
                self.kick.start(note, profile);
                self.sweep(BEATER, note, profile);
            }
            Drum::Tap if is_tuned(tap) => self.strike(tap, LOWEST_TAP, note, profile, music),
            Drum::Tap => self.sweep(TICK, note, profile),
            Drum::Hat | Drum::EchoingHat => self.sweep(HAT, note, profile),
            Drum::Crash => self.sweep(CRASH, note, profile),
            Drum::Brush => self.sweep(BRUSH, note, profile),
            Drum::ReverseCrash => self.reverse.start(note, profile),
        }
        if !drum.is_cymbal() {
            self.echoes = drum == Drum::EchoingHat;
        }
    }

    fn note_off(&mut self, id: NoteId) {
        self.reverse.note.release(id);
    }

    fn render(&mut self, profile: &Profile, music: &Music, mut out: StereoMut<'_>) {
        for (noise, shape) in self.noises.iter_mut().zip(&NOISES) {
            noise.render(profile, shape, music, &mut out);
        }
        self.reverse.render(profile, music, &mut out);
        self.kick.render(music, &mut out);
        self.struck.render(profile, music, out);
    }

    fn is_silent(&self) -> bool {
        self.struck.is_silent()
            && self.kick.hit.is_silent()
            && self.noises.iter().all(|noise| noise.hit.is_silent())
            && self.reverse.note.is_silent()
    }

    fn short_echoes(&self) -> [f32; 2] {
        // Repeats between the beats make more of a rhythm than those on it.
        if self.echoes { [0.5, 1.0] } else { [HARDLY; 2] }
    }
}

/// The level of a stroke: a short rise and a fall at an even pace, so that it is loudest where it
/// is hit.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Hit {
    strength: f32,
    /// The level at which it started, so that the stroke before it does not click.
    from: f32,
    /// Position in the rise, from 0 to 1.
    rise: f32,
    /// What the fall has left of it, from 1.
    left: f32,
}

impl Hit {
    fn start(&mut self, note: Note, profile: &Profile) {
        *self = Self {
            strength: note.velocity.gain() * profile.level,
            from: self.level(),
            rise: 0.0,
            left: 1.0,
        };
    }

    /// Moves on by some ticks and returns the level then. `rise` and `fall` are in seconds, the
    /// latter until 1% is left.
    fn advance(&mut self, rise: f32, fall: f32, ticks: usize) -> f32 {
        let seconds = ticks as f32 / SAMPLE_RATE as f32;
        self.rise = (self.rise + seconds / rise).min(1.0);
        self.left *= (-4.6 * seconds / fall).exp();
        if self.is_silent() {
            *self = Self::default();
        }
        self.level()
    }

    fn level(&self) -> f32 {
        (self.from + (self.strength - self.from) * ease(self.rise)) * self.left
    }

    /// Whether it is 100 dB below full level, or was never started.
    fn is_silent(&self) -> bool {
        self.left < 1e-5
    }
}

/// The low drum without a pitch: a sine that falls through more than two octaves and never settles.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Kick {
    hit: Hit,
    gain: f32,
    phase: f64,
    /// Its frequency at the next sample.
    hertz: f64,
}

impl Kick {
    /// The frequency it falls from, and the seconds in which that halves.
    const FROM: f64 = 170.0;
    const HALVES: f64 = 0.07;
    /// Seconds in which it rises, and then falls.
    const RISES: f32 = 0.007;
    const FALLS: f32 = 0.3;
    const LEVEL: f32 = 1.25;

    fn start(&mut self, note: Note, profile: &Profile) {
        self.hit.start(note, profile);
        self.hertz = Self::FROM;
    }

    fn render(&mut self, music: &Music, out: &mut StereoMut<'_>) {
        if self.hit.is_silent() {
            return;
        }
        let rate = f64::from(music.rate.hertz());
        let fall = (-1.0 / (Self::HALVES * rate)).exp2();
        let target = self.hit.advance(Self::RISES, Self::FALLS, out.ticks) * Self::LEVEL;
        let gain_step = (target - self.gain) / out.left.len() as f32;
        for (left, right) in out.left.iter_mut().zip(out.right.iter_mut()) {
            self.gain += gain_step;
            self.phase = (self.phase + self.hertz / rate).fract();
            self.hertz *= fall;
            let sample = (self.phase * TAU).sin() as f32 * self.gain;
            *left += sample;
            *right += sample;
        }
        self.gain = target;
        if self.hit.is_silent() {
            *self = Self::default();
        }
    }
}

/// How a drum made of noise sounds.
struct NoiseShape {
    /// Picks the [`WhiteNoise`].
    source: u8,
    /// Level next to the struck drums.
    level: f32,
    /// Seconds in which a stroke rises, and then falls. Without the latter, that is the release of
    /// the profile.
    rises: f32,
    falls: Option<f32>,
    /// The range of frequencies, in hertz. The upper end is where the filter is at medium
    /// brightness, as a multiple of the profile's cutoff, and the highest that it gets.
    from: f32,
    open: f32,
    up_to: f32,
    /// Octaves by which the filter closes until the stroke has faded.
    darkens: f32,
    /// How far strokes differ from each other in length and color, in octaves to either side.
    varies: f32,
}

/// The positions of the drums in [`NOISES`].
const BRUSH: usize = 0;
const BEATER: usize = 1;
const TICK: usize = 2;
const HAT: usize = 3;
const CRASH: usize = 4;

const NOISES: [NoiseShape; 5] = [
    // The brush: it leaves the lows to the thud, and never hisses.
    NoiseShape {
        source: 3,
        level: 6.6,
        rises: 0.01,
        falls: None,
        from: 280.0,
        open: 1.0,
        up_to: 1600.0,
        darkens: 0.0,
        varies: 0.0,
    },
    // What the beater of the kick adds.
    NoiseShape {
        source: 4,
        level: 4.2,
        rises: 0.01,
        falls: Some(0.12),
        from: 60.0,
        open: 0.5,
        up_to: 600.0,
        darkens: 0.0,
        varies: 0.2,
    },
    // The tap without a pitch.
    NoiseShape {
        source: 5,
        level: 13.0,
        rises: 0.007,
        falls: Some(0.09),
        from: 500.0,
        open: 1.8,
        up_to: 2000.0,
        darkens: 0.0,
        varies: 0.3,
    },
    // The hats: high next to the others, but far from crisp.
    NoiseShape {
        source: 6,
        level: 3.3,
        rises: 0.006,
        falls: Some(0.08),
        from: 1500.0,
        open: 4.2,
        up_to: 3400.0,
        darkens: 0.0,
        varies: 0.4,
    },
    // The crash.
    NoiseShape {
        source: 7,
        level: 0.5,
        rises: 0.01,
        falls: Some(4.0),
        from: 500.0,
        open: 3.4,
        up_to: 3200.0,
        darkens: 1.2,
        varies: 0.6,
    },
];

/// The brighter the listener wants it, the more noise the filter lets through. Its level makes up
/// for that with this power of the cutoff's distance from where it is at medium brightness.
const EVENED: f32 = 0.8;

/// A drum made of noise. Another stroke goes on from its level.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct NoiseDrum {
    hit: Hit,
    /// How far this stroke opens the filter, in octaves, and how much longer than usual it falls.
    opened: f32,
    longer: f32,
    band: Band,
}

impl NoiseDrum {
    fn start(&mut self, note: Note, profile: &Profile, shape: &NoiseShape) {
        self.hit.start(note, profile);
        self.opened = varied(note, "color") * shape.varies;
        self.longer = (varied(note, "length") * shape.varies).exp2();
    }

    fn render(
        &mut self,
        profile: &Profile,
        shape: &NoiseShape,
        music: &Music,
        out: &mut StereoMut<'_>,
    ) {
        if self.hit.is_silent() {
            return;
        }
        let falls = shape.falls.unwrap_or(profile.release) * self.longer;
        let level = self.hit.advance(shape.rises, falls, out.ticks);
        let opened = self.opened - shape.darkens * (1.0 - self.hit.left);
        self.band.render(profile, shape, opened, level, music, out);
        if self.hit.is_silent() {
            *self = Self::default();
        }
    }
}

/// A crash played backwards: it swells until its note ends. It never gets to its full level, so the
/// longer it swells, the louder it is when it stops.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct ReverseCrash {
    note: HeldNote,
    opened: f32,
    band: Band,
}

impl ReverseCrash {
    /// Level next to that of the crash.
    const LEVEL: f32 = 1.1;

    fn start(&mut self, note: Note, profile: &Profile) {
        let swell = Profile {
            attack: 8.0,
            release: 0.15,
            ..*profile
        };
        self.opened = varied(note, "color") * NOISES[CRASH].varies;
        self.note.start(note, &swell);
    }

    fn render(&mut self, profile: &Profile, music: &Music, out: &mut StereoMut<'_>) {
        if self.note.is_silent() {
            return;
        }
        let shape = &NOISES[CRASH];
        let level = self.note.advance(profile, out.ticks) * Self::LEVEL;
        let opened = self.opened - shape.darkens * (1.0 - self.note.height());
        self.band.render(profile, shape, opened, level, music, out);
        if self.note.is_silent() {
            *self = Self::default();
        }
    }
}

/// How a stroke differs from others, from -1 to 1. The number of its note decides.
fn varied(note: Note, what: &str) -> f32 {
    let place = Chance::new(note.id.0).choose(note.element, 0, what, 1 << 16);
    place as f32 / 32_768.0 - 1.0
}

/// Noise from a range of frequencies.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Band {
    /// Gain at the last sample rendered.
    gain: f32,
    /// Low-pass stages, one after the other, for each side.
    stages: [[f32; 4]; 2],
    /// What is below the range on each side, which is taken out.
    lows: [f32; 2],
}

impl Band {
    /// `opened` says how many octaves the filter is open beyond where the profile has it.
    fn render(
        &mut self,
        profile: &Profile,
        shape: &NoiseShape,
        opened: f32,
        level: f32,
        music: &Music,
        out: &mut StereoMut<'_>,
    ) {
        let cutoff = |opened| (profile.open_cutoff(opened) * shape.open).min(shape.up_to);
        let even = (profile.cutoff * shape.open / cutoff(0.0)).powf(EVENED);
        // Taking out the lows makes everything quieter, and more so at a lower rate.
        let [clock, own] = [Rate::CLOCK, music.rate].map(|rate| {
            let thin = step(shape.from, rate);
            (1.0 - thin) / (thin * rate.hertz() as f32)
        });
        let as_loud = clock / own;
        let target = level * shape.level * even * as_loud;
        let gain_step = (target - self.gain) / out.left.len() as f32;
        let corner = cutoff(opened);
        let darken = step(corner, music.rate);
        let thin = step(shape.from, music.rate);
        let filters = LowPasses { stages: 4, corner };
        let mut noise = WhiteNoise::new(shape.source, music.transport.time(), music.rate, filters);
        let [near, far] = spread(profile.width);
        let samples = out.left.iter_mut().zip(out.right.iter_mut());
        for (left, right) in samples {
            let [a, b] = noise.draw();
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
    }
}

#[cfg(test)]
mod tests {
    use super::{Drum::*, *};
    use crate::{
        audio::{BLOCK, SAMPLE_RATE, StereoBlock},
        event::Velocity,
        harmony::{Chord, PitchClass},
        instruments::{InstrumentId, testing::Player},
        test_sound::{Recording, peak, spectrum},
    };

    const KITS: [InstrumentId; 4] = [
        InstrumentId::FeltDrums,
        InstrumentId::HandDrums,
        InstrumentId::PaperDrums,
        InstrumentId::WoodDrums,
    ];

    fn player(id: InstrumentId, root: PitchClass) -> Player {
        let mut player = Player::new(id);
        let chord = Chord::new(root, &[3, 7, 10]);
        (player.music.harmony.chord, player.music.harmony.next) = (chord, chord);
        player
    }

    /// Whether the low drum of a kit is a kick.
    fn has_kick(id: InstrumentId) -> bool {
        matches!(id, InstrumentId::PaperDrums | InstrumentId::WoodDrums)
    }

    /// Four seconds from the start of one stroke. A reverse crash stops after three.
    fn stroke(id: InstrumentId, drum: Drum, brightness: f32) -> Recording {
        let mut player = player(id, PitchClass::D);
        player.profile.brightness = brightness;
        player.strike(drum.pitch().0, 100);
        let start = player.play(3.0);
        player.release(drum.pitch().0);
        start.then(player.play(1.0))
    }

    /// The power in a stroke for every frequency, in steps of 0.73 Hz.
    fn power(stroke: &Recording) -> Vec<f64> {
        const LENGTH: usize = 1 << 16;
        // The loudest part is in the middle, where the window of the spectrum is open.
        let samples = &stroke.left;
        let loudest = samples.iter().map(|s| s.abs()).enumerate();
        let loudest = loudest
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(0, |(at, _)| at);
        let mut sound = vec![0.0; LENGTH];
        for (index, out) in sound.iter_mut().enumerate() {
            let sample = (loudest + index).checked_sub(LENGTH / 2);
            *out = sample
                .and_then(|at| samples.get(at))
                .copied()
                .unwrap_or(0.0);
        }
        spectrum(&sound)
    }

    fn bin(hertz: f64) -> usize {
        (hertz * 65_536.0 / f64::from(SAMPLE_RATE)) as usize
    }

    fn decibels(power: f64) -> f64 {
        10.0 * power.log10()
    }

    /// Every combination of kit, drum and brightness.
    fn all() -> impl Iterator<Item = (InstrumentId, Drum, f32)> {
        let drums = KITS
            .into_iter()
            .flat_map(|id| Drum::ALL.map(|drum| (id, drum)));
        drums.flat_map(|(id, drum)| [0.0, 0.5, 1.0].map(|brightness| (id, drum, brightness)))
    }

    #[test]
    fn cymbals_leave_the_echo_of_a_hat_alone() {
        let sends = |drums: &[Drum]| {
            let mut player = player(InstrumentId::PaperDrums, PitchClass::D);
            for drum in drums {
                player.strike(drum.pitch().0, 100);
            }
            player.instrument.get().short_echoes()
        };
        let [open, closed] = [EchoingHat, Hat].map(|hat| sends(&[hat]));
        assert!(open[0] > closed[0] && open[1] > closed[1]);
        for cymbal in [Crash, ReverseCrash] {
            assert_eq!(sends(&[EchoingHat, cymbal]), open);
            assert_eq!(sends(&[Hat, cymbal]), closed);
        }
        assert_eq!(sends(&[EchoingHat, Thud]), closed);
    }

    #[test]
    fn no_drum_is_crisp_and_the_thud_is_lowest() {
        for (id, drum, brightness) in all() {
            let power = power(&stroke(id, drum, brightness));
            let above = |hertz| {
                let all = power.iter().sum::<f64>();
                decibels(power[bin(hertz)..].iter().sum::<f64>() / all)
            };
            let case = format!("{id:?} {drum:?} at {brightness}");
            println!(
                "{case}: {:.0} {:.0} {:.0}",
                above(200.0),
                above(4000.0),
                above(8000.0)
            );
            let (crisp, limit) = match drum {
                Hat | EchoingHat => (8000.0, -20.0),
                Crash | ReverseCrash => (6000.0, -20.0),
                _ => (4000.0, -25.0),
            };
            assert!(above(crisp) < limit, "{case}: {} dB", above(crisp));
            assert_eq!(above(200.0) > -10.0, drum != Thud, "{case}");
        }
    }

    #[test]
    fn drums_of_noise_are_equally_loud_at_every_rate() {
        // Hats have hardly anything above half of the lower rate.
        let rates = [16_000, 192_000].map(|hertz| Rate::new(hertz).expect("in the range"));
        for drum in Drum::ALL {
            let level = |rate: Rate| {
                let mut player = player(InstrumentId::PaperDrums, PitchClass::D).at_rate(rate);
                let mut power = 0.0;
                // Many strokes, because each has other noise.
                for _ in 0..30 {
                    player.strike(drum.pitch().0, 100);
                    let heard = player.play(0.5).left;
                    power += heard.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>();
                }
                decibels(power / f64::from(rate.hertz()))
            };
            let usual = level(Rate::CLOCK);
            for rate in rates {
                let wrong = level(rate) - usual;
                assert!(wrong.abs() < 0.5, "{drum:?} at {rate:?}: {wrong} dB");
            }
        }
    }

    #[test]
    fn kick_falls_equally_fast_at_every_rate() {
        const TIMES: usize = 4;
        let [usual, other] = [1, TIMES].map(|times| {
            let rate = Rate::new(times as u32 * SAMPLE_RATE).expect("a rate in the range");
            let mut kick = Kick::default();
            let note = Note {
                id: NoteId(1),
                element: Element::Percussion,
                pitch: Thud.pitch(),
                velocity: Velocity(100),
            };
            kick.start(note, &InstrumentId::PaperDrums.definition().profile);
            let music = Music {
                rate,
                ..Music::default()
            };
            let mut heard = Vec::new();
            for _ in 0..100 {
                let mut block = StereoBlock::SILENCE;
                block.silence(times * BLOCK);
                kick.render(&music, &mut block.slice_mut(0..times * BLOCK, BLOCK));
                heard.extend(block.left);
            }
            heard
        });
        let error = usual
            .iter()
            .zip(other.iter().skip(TIMES - 1).step_by(TIMES));
        let error = error.fold(0.0, |most: f32, (a, b)| most.max((a - b).abs()));
        assert!(error < 0.02 * peak(&usual), "{error}");
    }

    /// How far the strongest tone stands out from what is around it, in decibels: the power in a
    /// twelfth of an octave next to that in the octave around it, for the same width.
    fn prominence(stroke: &Recording) -> f64 {
        let power = power(stroke);
        let mean = |from: f64, to: f64| {
            let bins = &power[bin(from)..=bin(to)];
            bins.iter().sum::<f64>() / bins.len() as f64
        };
        let all = power.iter().sum::<f64>();
        let tones = (0..60).map(|step| 40.0 * 2_f64.powf(f64::from(step) / 12.0));
        tones
            .filter(|tone| {
                let near = &power[bin(tone / 1.4)..=bin(tone * 1.4)];
                // Elsewhere there is next to nothing to stand out.
                near.iter().sum::<f64>() > all * 0.1
            })
            .map(|tone| decibels(mean(tone / 1.03, tone * 1.03) / mean(tone / 1.41, tone * 1.41)))
            .fold(0.0, f64::max)
    }

    #[test]
    fn kick_has_no_dominant_tone_and_is_gone_soon() {
        for id in KITS {
            let kicks = [PitchClass::D, PitchClass::D.up(5)].map(|root| {
                let mut player = player(id, root);
                player.strike(Thud.pitch().0, 100);
                player.play(3.0)
            });
            let tone = prominence(&kicks[0]);
            let rest = kicks[0].between(0.4, 1.0).peak() / kicks[0].peak();
            println!("{id:?}: the strongest tone stands out by {tone:.1} dB, {rest:.3} left");
            assert_eq!(tone < 4.0, has_kick(id), "{id:?}");
            assert!(rest < 0.02 || !has_kick(id), "{id:?}");
            // The chord makes no difference to it.
            assert_eq!(kicks[0] == kicks[1], has_kick(id), "{id:?}");
        }
    }

    #[test]
    fn drums_are_in_balance_at_any_brightness() {
        for (id, drum, brightness) in all() {
            let stroke = stroke(id, drum, brightness);
            let heard = match drum {
                ReverseCrash => stroke.between(2.0, 3.0),
                _ => stroke.between(0.0, 1.0),
            };
            let loudness = heard.loudness();
            println!("{id:?} {drum:?} at {brightness}: {loudness:.1}");
            let expected = match drum {
                Hat | EchoingHat => -53.0..-41.0,
                Crash | ReverseCrash => -59.0..-41.0,
                _ => -42.0..-31.0,
            };
            assert!(expected.contains(&loudness), "{id:?} {drum:?}: {loudness}");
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
            assert!(
                start < heard.peak() * 0.4,
                "{id:?} {drum:?}: {start} {}",
                heard.peak()
            );
            let after = released.play(1.0);
            if drum == ReverseCrash {
                assert!(
                    after.between(0.5, 1.0).peak() < heard.peak() * 0.01,
                    "{id:?}"
                );
                player.release(drum.pitch().0);
            } else {
                assert_eq!(after, heard, "a release changes nothing");
            }
            player.play(14.0);
            assert!(player.is_silent(), "{id:?} {drum:?}");
            assert!(player.play(0.1).peak() <= 0.0);
        }
    }

    /// The first and the last second at which a stroke is within 1.5 dB of its loudest 20 ms, of the
    /// average power over strokes that differ.
    fn loudest(strokes: &[Recording]) -> (f32, f32) {
        const WINDOW: usize = SAMPLE_RATE as usize / 50;
        let mut power = vec![0.0; strokes[0].left.len()];
        for stroke in strokes {
            for (power, sample) in power.iter_mut().zip(&stroke.left) {
                *power += sample * sample;
            }
        }
        let windows = power.windows(WINDOW).step_by(48);
        let sums: Vec<f32> = windows.map(|window| window.iter().sum()).collect();
        let enough = sums.iter().copied().fold(0.0, f32::max) * 0.7;
        let middle = |at: usize| (at * 48 + WINDOW / 2) as f32 / SAMPLE_RATE as f32;
        let first = sums.iter().position(|&sum| sum >= enough);
        let last = sums.iter().rposition(|&sum| sum >= enough);
        (middle(first.unwrap_or(0)), middle(last.unwrap_or(0)))
    }

    #[test]
    fn strokes_are_loudest_on_their_beat_and_a_reverse_crash_where_it_ends() {
        for (id, drum, brightness) in all() {
            let strokes = [0.0, 0.3, 0.6, 0.9, 1.2, 1.5, 1.8, 2.1].map(|wait| {
                let mut player = player(id, PitchClass::D);
                player.profile.brightness = brightness;
                // Another moment has other noise.
                player.play(wait);
                player.strike(drum.pitch().0, 100);
                let heard = player.play(3.0);
                player.release(drum.pitch().0);
                heard.then(player.play(1.0))
            });
            let (first, last) = loudest(&strokes);
            println!("{id:?} {drum:?} at {brightness}: {first:.3} to {last:.3} s");
            if drum == ReverseCrash {
                assert!((2.95..3.05).contains(&last), "{id:?}: {last}");
                assert!(first > 1.5, "{id:?}: {first}");
            } else {
                assert!(first < 0.03, "{id:?} {drum:?}: {first}");
            }
        }
    }

    #[test]
    fn struck_drums_follow_the_chord_from_the_middle() {
        for id in KITS {
            for (drum, d, g) in [(Thud, 73.42, 98.0), (Tap, 293.66, 392.0)] {
                if has_kick(id) && (drum == Thud || id == InstrumentId::PaperDrums) {
                    continue;
                }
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
        for drum in Drum::ALL {
            assert_eq!(Drum::of(drum.pitch()), drum);
        }
        let played = [0, 35, 38, 46, 57, 127].map(|pitch| Drum::of(Pitch(pitch)));
        assert_eq!(played, [Thud, Thud, Tap, EchoingHat, Crash, ReverseCrash]);
    }
}
