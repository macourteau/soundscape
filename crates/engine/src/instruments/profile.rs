use std::{array, f64::consts::TAU};

use super::{drums::Kit, unison::Unison};
use crate::{Transport, dsp::LowPassResponse};

/// The most partials a sound is described with.
pub const PARTIALS: usize = 16;

/// The settings of a synthesis method that make it a particular instrument.
///
/// Everything that may drift, or change while one instrument becomes another, is here. A method
/// ignores the settings it has no use for. What a note takes from the profile when it starts, it
/// keeps: the times of its envelope, the frequencies and damping of its partials, their detune, and
/// everything about a sound that is struck. The rest also shapes notes that already sound, so that
/// a held one goes along when its instrument turns into another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profile {
    /// Fixed trim that makes instruments equally loud.
    pub level: f32,

    /// Seconds until a note is close to its full level.
    pub attack: f32,
    /// Seconds from there until it is close to its sustained level.
    pub decay: f32,
    /// Level at which a held note stays, as a share of its full level.
    pub sustain: f32,
    /// Seconds until a released note is close to silence.
    pub release: f32,
    /// How much faster a struck note fades once it is released, in nepers (8.7 dB) per second. At 0
    /// it rings on as if nothing had happened.
    pub damper: f32,
    /// How much a note is plucked and not played, from 0 to 1. A plucked one is at its height when
    /// its attack ends and falls from there, and its partials start together, as those of a string
    /// that is let go. An unplucked one goes on swelling after a quick attack.
    pub pluck: f32,
    /// How loud the finger is on the string when a note starts, next to the note.
    pub finger: f32,

    /// What the sound consists of before the filter.
    pub partials: [Partial; PARTIALS],
    /// Distance in hertz between the tones that make up a partial.
    ///
    /// Sound sways at this rate. Keep it below 1, because it trembles above that.
    pub detune: f32,
    /// How much breath surrounds the first partials, next to their own strength, from 0 to 1.
    pub air: f32,
    /// How far the partials are those of a pulse wave whose width moves slowly, from 0, not at all,
    /// to 1.
    pub narrowing: f32,
    /// What stays level while the width of that pulse moves: at 0 the first partial, and at 1 the
    /// power of all, so that the sound is about as loud at any width.
    pub evenness: f32,
    /// The waveforms that a filtered sound starts from, in place of the partials.
    pub waves: Waves,
    /// Slightly detuned copies of each note that come and go. [`detune`](Self::detune) is their
    /// distance from it.
    pub unison: Unison,
    /// What a kit of drums plays besides its partials.
    pub(crate) kit: &'static Kit,
    /// How a piano is built. Its partials follow from that, and its [`detune`](Self::detune) is the
    /// distance of the strings of one key.
    pub case: Case,
    /// How hard each voice is driven into a soft curve. At 0 it stays clean. The same drive bends
    /// every instrument equally, whatever its [`level`](Self::level). For a struck sound the curve is
    /// the pickup of an electric piano, and this is how wide the strongest A4 swings in front of it.
    /// Filtered waveforms are bent in each stage of their filter instead, always evenly, and get
    /// darker with it.
    pub drive: f32,
    /// How uneven that curve is, from 0. An uneven one adds even harmonics. The pickup needs more
    /// than 0: it is how far from its middle the tine rests.
    pub offset: f32,
    /// How far the keys of a struck sound differ from each other, always in the same way, from 0
    /// to 1.
    pub tolerance: f32,
    /// Seconds until a glide from one note to the next has almost arrived.
    pub glide: f32,

    /// Frequency in hertz above which partials get weaker, at medium brightness.
    pub cutoff: f32,
    /// Strength of partials at the cutoff. At 0.7 the filter is flat below it; more makes a peak.
    pub resonance: f32,
    /// Octaves above the cutoff at which the filter starts each note. Below zero it opens instead.
    pub sweep: f32,
    /// Seconds until the filter is close to the cutoff.
    pub sweep_time: f32,
    /// How far the filter is open, from 0 to 1. The listener's control moves it.
    pub brightness: f32,

    /// How fast noise gets weaker towards the top: its strength falls with this power of the
    /// frequency.
    pub slope: f32,

    /// How far partials swell and fade, each on its own, from 0 to 1. A struck sound moves from side
    /// to side instead.
    pub motion: f32,
    /// Seconds that such a swell lasts, about.
    pub motion_time: f32,
    /// Octaves by which the filter opens and closes again every four bars, in time with the beat.
    /// It is furthest closed on the first beat, where the bass and new chords come in.
    pub tide: f32,
    /// How far whole octaves of tuned noise swell and fade, each on its own, from 0 to 1. Like wind,
    /// it then shifts between darker and brighter, about as fast as the swells of its bands.
    pub gusts: f32,
    /// From 0, the same on both sides, to 1, as different as the method allows.
    pub width: f32,

    /// How much of the sound goes to the shared reverb.
    pub reverb_send: f32,
    /// How much of the sound goes to the shared echo.
    pub echo_send: f32,
}

impl Profile {
    /// A steady sine in the middle, without effects. Instruments start from it and name only what
    /// makes them different.
    pub const PLAIN: Self = Self {
        level: 1.0,
        attack: 0.05,
        decay: 1.0,
        sustain: 1.0,
        release: 0.5,
        damper: 0.0,
        pluck: 0.0,
        finger: 0.0,
        partials: harmonics(&[1.0]),
        detune: 0.0,
        air: 0.0,
        narrowing: 0.0,
        evenness: 0.0,
        waves: Waves::NONE,
        unison: Unison::NONE,
        kit: &Kit::NONE,
        case: Case::NONE,
        drive: 0.0,
        offset: 0.0,
        tolerance: 0.0,
        glide: 0.35,
        cutoff: 20_000.0,
        resonance: 0.7,
        sweep: 0.0,
        sweep_time: 1.0,
        brightness: 0.5,
        slope: 0.85,
        motion: 0.0,
        motion_time: 30.0,
        tide: 0.0,
        gusts: 0.0,
        width: 0.0,
        reverb_send: 0.0,
        echo_send: 0.0,
    };

    /// The profile at a moment of its drift. `place` says where a setting is between its limits,
    /// from -1 to 1, given its name and the seconds it takes from one point to the next.
    ///
    /// These times differ, so that no two settings turn around together.
    #[must_use]
    pub fn drifted(&self, limits: &Drift, place: impl Fn(&str, u32) -> f32) -> Self {
        let moved = |limit: f32, name, seconds| {
            if limit > 0.0 {
                limit * place(name, seconds)
            } else {
                0.0
            }
        };
        let factor = |limit, name, seconds| moved(limit, name, seconds).exp2();
        Self {
            attack: self.attack * factor(limits.attack, "attack", 210),
            release: self.release * factor(limits.release, "release", 170),
            cutoff: self.cutoff * factor(limits.cutoff, "cutoff", 130),
            slope: self.slope + moved(limits.slope, "slope", 70),
            motion: self.motion + moved(limits.motion, "motion", 100),
            motion_time: self.motion_time * factor(limits.motion_time, "motion time", 150),
            tide: self.tide + moved(limits.tide, "tide", 110),
            echo_send: self.echo_send * factor(limits.echo_send, "echo send", 190),
            ..*self
        }
    }

    /// A profile on the way from this one, at 0, to another one, at 1. Times and frequencies move
    /// by equal ratios.
    #[must_use]
    pub fn blend(&self, to: &Self, progress: f32) -> Self {
        let line = |from: f32, to: f32| from + (to - from) * progress;
        let ratio = |from: f32, to: f32| from * (to / from).powf(progress);
        let from = self;
        // Without a drive the offset means nothing. If it moved along with the drive, the even
        // harmonics would come in so late that the sound has hardly any halfway. The evenness means
        // nothing without a narrowing.
        let with = |amount: fn(&Self) -> f32, setting: fn(&Self) -> f32| match (
            amount(from) > 0.0,
            amount(to) > 0.0,
        ) {
            (true, false) => setting(from),
            (false, true) => setting(to),
            _ => line(setting(from), setting(to)),
        };
        Self {
            level: ratio(from.level, to.level),
            attack: ratio(from.attack, to.attack),
            decay: ratio(from.decay, to.decay),
            sustain: line(from.sustain, to.sustain),
            release: ratio(from.release, to.release),
            damper: line(from.damper, to.damper),
            pluck: line(from.pluck, to.pluck),
            finger: line(from.finger, to.finger),
            partials: blend_partials(from, to, progress),
            detune: line(from.detune, to.detune),
            air: line(from.air, to.air),
            narrowing: line(from.narrowing, to.narrowing),
            evenness: with(|p| p.narrowing, |p| p.evenness),
            waves: Waves {
                sawtooth: line(from.waves.sawtooth, to.waves.sawtooth),
                triangle: line(from.waves.triangle, to.waves.triangle),
                pulse: line(from.waves.pulse, to.waves.pulse),
                pulse_width: line(from.waves.pulse_width, to.waves.pulse_width),
                movement: line(from.waves.movement, to.waves.movement),
            },
            unison: from.unison.blend(to.unison, progress),
            // No kit turns into another one.
            kit: from.kit,
            case: Case {
                size: line(from.case.size, to.case.size),
                felt: line(from.case.felt, to.case.felt),
                knock: line(from.case.knock, to.case.knock),
            },
            drive: line(from.drive, to.drive),
            offset: with(|p| p.drive, |p| p.offset),
            tolerance: line(from.tolerance, to.tolerance),
            glide: ratio(from.glide, to.glide),
            cutoff: ratio(from.cutoff, to.cutoff),
            resonance: line(from.resonance, to.resonance),
            sweep: line(from.sweep, to.sweep),
            sweep_time: ratio(from.sweep_time, to.sweep_time),
            brightness: line(from.brightness, to.brightness),
            slope: line(from.slope, to.slope),
            motion: line(from.motion, to.motion),
            motion_time: ratio(from.motion_time, to.motion_time),
            tide: line(from.tide, to.tide),
            gusts: line(from.gusts, to.gusts),
            width: line(from.width, to.width),
            reverb_send: line(from.reverb_send, to.reverb_send),
            echo_send: line(from.echo_send, to.echo_send),
        }
    }

    /// Octaves by which the tide opens the filter at a moment.
    pub(super) fn tide(&self, transport: Transport) -> f32 {
        // Even at the fastest tempo it takes eight seconds, far too slow to be heard as a pulse.
        const BARS: u32 = 4;
        -self.tide * (transport.phase(BARS) * TAU).cos() as f32
    }

    /// The cutoff of the filter as far open as the brightness says, and by some octaves more.
    pub(super) fn open_cutoff(&self, octaves: f32) -> f32 {
        /// Octaves that the filter opens while the brightness goes from 0 to 1.
        const BRIGHTNESS_RANGE: f32 = 3.0;
        let octaves = octaves + (self.brightness - 0.5) * BRIGHTNESS_RANGE;
        self.cutoff * octaves.exp2()
    }

    /// The filter with its [`open_cutoff`](Self::open_cutoff).
    pub(super) fn filter(&self, octaves: f32) -> LowPassResponse {
        LowPassResponse::new(self.open_cutoff(octaves), self.resonance)
    }
}

/// The partials on the way from one profile to another. Their levels add up so that the loudness
/// changes evenly.
///
/// Where both have the same partial, only its level changes. Elsewhere the first one fades out
/// before the second one fades in, one place of the list after the other. A frequency that moved
/// from one to the other would be heard as a glide, and in a bell it would jump from note to note.
fn blend_partials(from: &Profile, to: &Profile, progress: f32) -> [Partial; PARTIALS] {
    /// Share of the way in which one place exchanges its partial.
    const EXCHANGE: f32 = 0.5;
    /// A note in the middle of the range, in hertz.
    const TYPICAL: f32 = 220.0;

    let pairs: [_; PARTIALS] = array::from_fn(|place| (from.partials[place], to.partials[place]));
    let is_exchanged =
        |(a, b): &(Partial, Partial)| a.is_heard() && b.is_heard() && !same_ratio(a.ratio, b.ratio);
    let exchanges = pairs.iter().filter(|pair| is_exchanged(pair)).count();
    let apart = (1.0 - EXCHANGE) / (exchanges.max(2) - 1) as f32;
    let mut start = 0.0;
    let mut partials = pairs.map(|(a, b)| {
        if is_exchanged(&(a, b)) {
            let way = 2.0 * ((progress - start) / EXCHANGE).clamp(0.0, 1.0);
            start += apart;
            if way < 1.0 {
                a.at_level(blend_level(a.level, 0.0, way))
            } else {
                b.at_level(blend_level(0.0, b.level, way - 1.0))
            }
        } else {
            let mut partial = if a.is_heard() { a } else { b };
            // A place that is not used has no damping of its own.
            if a.is_heard() && b.is_heard() {
                partial.damping = a.damping + (b.damping - a.damping) * progress;
            }
            partial.at_level(blend_level(a.level, b.level, progress))
        }
    });

    let power = |partials: &[Partial], cutoff, resonance| {
        let filter = LowPassResponse::new(cutoff, resonance);
        let heard = |p: &Partial| p.level * filter.gain(p.ratio * TYPICAL) / filter.gain(TYPICAL);
        partials.iter().map(|p| heard(p).powi(2)).sum::<f32>()
    };
    let [first, last] = [from, to].map(|p| power(&p.partials, p.cutoff, p.resonance));
    let present = power(
        &partials,
        from.cutoff * (to.cutoff / from.cutoff).powf(progress),
        from.resonance + (to.resonance - from.resonance) * progress,
    );
    if present > 0.0 {
        let wanted = first * (last / first).powf(progress);
        let makeup = (wanted / present).sqrt();
        partials = partials.map(|partial| partial.at_level(partial.level * makeup));
    }
    partials
}

/// A level on the way from one to another, in steps that sound about even. In a straight line, a
/// partial that fades to nothing would do most of its fading at the end.
fn blend_level(from: f32, to: f32, progress: f32) -> f32 {
    (from.sqrt() + (to.sqrt() - from.sqrt()) * progress).powi(2)
}

/// Whether two ratios are those of the same partial.
pub(super) fn same_ratio(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

/// How far settings of a [`Profile`] move by themselves, to either side of their value.
///
/// They take minutes. A setting that moves faster in another way, such as the filter of a drone
/// with its tide, should not drift as well.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drift {
    /// Octaves: 1 lets the attack get half and twice as long.
    pub attack: f32,
    /// Octaves.
    pub release: f32,
    /// Octaves.
    pub cutoff: f32,
    /// In the unit of [`Profile::slope`].
    pub slope: f32,
    /// In the unit of [`Profile::motion`].
    pub motion: f32,
    /// Octaves.
    pub motion_time: f32,
    /// In the unit of [`Profile::tide`].
    pub tide: f32,
    /// Octaves: 1 lets the echoes get half and twice as much.
    pub echo_send: f32,
}

impl Drift {
    /// Nothing moves.
    pub const NONE: Self = Self {
        attack: 0.0,
        release: 0.0,
        cutoff: 0.0,
        slope: 0.0,
        motion: 0.0,
        motion_time: 0.0,
        tide: 0.0,
        echo_send: 0.0,
    };
}

/// How strong each waveform is in a filtered sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Waves {
    /// Every harmonic.
    pub sawtooth: f32,
    /// Odd harmonics that get weaker quickly.
    pub triangle: f32,
    /// The harmonics that its width leaves.
    pub pulse: f32,
    /// Share of a cycle that the pulse is high, from 0 to 0.5, which is a square.
    pub pulse_width: f32,
    /// How far that share moves by itself to either side.
    pub movement: f32,
}

impl Waves {
    /// Silence.
    pub const NONE: Self = Self {
        sawtooth: 0.0,
        triangle: 0.0,
        pulse: 0.0,
        pulse_width: 0.5,
        movement: 0.0,
    };
}

/// What sets one piano apart from another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Case {
    /// From 0, an upright, to 1, a grand. A larger one has longer and thinner strings.
    pub size: f32,
    /// How much felt hangs between the hammers and the strings, from 0 to 1.
    pub felt: f32,
    /// How loud hammer and key knock at the wood, next to the note.
    pub knock: f32,
}

impl Case {
    /// No piano.
    pub const NONE: Self = Self {
        size: 0.0,
        felt: 0.0,
        knock: 0.0,
    };

    /// How fast a string of middle C loses its energy to the bridge, in nepers per second.
    pub(super) fn bridge(&self) -> f32 {
        1.45 - 0.2 * self.size
    }
}

/// One sine of a sound, or one band of tuned noise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Partial {
    /// Its frequency as a multiple of the note's.
    pub ratio: f32,
    /// Its strength.
    pub level: f32,
    /// How fast it fades while the note goes on, in nepers (8.7 dB) per second.
    pub damping: f32,
}

impl Partial {
    /// A place in the list that is not used.
    pub const NONE: Self = Self::steady(0.0, 0.0);

    /// A partial that lasts as long as its note.
    #[must_use]
    pub const fn steady(ratio: f32, level: f32) -> Self {
        Self {
            ratio,
            level,
            damping: 0.0,
        }
    }

    pub(super) fn is_heard(&self) -> bool {
        self.level > 0.0
    }

    const fn at_level(self, level: f32) -> Self {
        Self { level, ..self }
    }
}

/// Partials at whole multiples of the note, from their levels.
///
/// Those without a level are silent but have a ratio, so that a held note can gain them while its
/// instrument turns into one that has them.
#[must_use]
pub const fn harmonics(levels: &[f32]) -> [Partial; PARTIALS] {
    let mut partials = [Partial::NONE; PARTIALS];
    let mut index = 0;
    while index < PARTIALS {
        let level = if index < levels.len() {
            levels[index]
        } else {
            0.0
        };
        partials[index] = Partial::steady((index + 1) as f32, level);
        index += 1;
    }
    partials
}

/// Levels of the harmonics of a sawtooth.
pub(super) const fn sawtooth() -> [f32; PARTIALS] {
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
    use super::*;

    #[test]
    fn drift_moves_every_setting_to_the_same_side() {
        let steady = Profile {
            motion: 0.5,
            tide: 0.4,
            echo_send: 0.2,
            ..Profile::PLAIN
        };
        let limits = Drift {
            attack: 1.0,
            release: 1.0,
            cutoff: 1.0,
            slope: 0.25,
            motion: 0.25,
            motion_time: 1.0,
            tide: 0.25,
            echo_send: 1.0,
        };
        let most = steady.drifted(&limits, |_, _| 1.0);
        let expected = Profile {
            attack: 0.1,
            release: 1.0,
            cutoff: 40_000.0,
            slope: 1.1,
            motion: 0.75,
            motion_time: 60.0,
            tide: 0.65,
            echo_send: 0.4,
            ..steady
        };
        assert_eq!(most, expected);
        assert_eq!(steady.drifted(&Drift::NONE, |_, _| 1.0), steady);
    }

    #[test]
    fn curve_that_only_one_profile_has_keeps_its_offset() {
        let clean = Profile::PLAIN;
        let driven = Profile {
            drive: 2.0,
            offset: 0.6,
            ..clean
        };
        for progress in [0.1, 0.5, 0.9] {
            for (from, to) in [(&clean, &driven), (&driven, &clean)] {
                let offset = from.blend(to, progress).offset;
                assert!((offset - 0.6).abs() < 1e-6, "{offset} at {progress}");
            }
        }
    }

    #[test]
    fn narrowing_that_only_one_profile_has_keeps_its_evenness() {
        let plain = Profile::PLAIN;
        let narrowed = Profile {
            narrowing: 1.0,
            evenness: 1.0,
            ..plain
        };
        for progress in [0.1, 0.5, 0.9] {
            for (from, to) in [(&plain, &narrowed), (&narrowed, &plain)] {
                let evenness = from.blend(to, progress).evenness;
                assert!((evenness - 1.0).abs() < 1e-6, "{evenness} at {progress}");
            }
        }
    }

    #[test]
    fn partial_that_only_one_profile_has_keeps_its_frequency_and_damping() {
        let one = Profile::PLAIN;
        let mut two = Profile::PLAIN;
        two.partials[1] = Partial {
            ratio: 2.0,
            level: 0.5,
            damping: 1.5,
        };
        for progress in [0.0, 0.1, 0.9] {
            let blended = [one.blend(&two, progress), two.blend(&one, progress)];
            for Partial { ratio, damping, .. } in blended.map(|profile| profile.partials[1]) {
                assert_eq!([ratio, damping], [2.0, 1.5], "at {progress}");
            }
        }
    }
}
