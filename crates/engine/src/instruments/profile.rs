use std::f64::consts::TAU;

use crate::{Transport, dsp::LowPassResponse};

/// The most partials a sound is described with.
pub const PARTIALS: usize = 16;

/// The settings of a synthesis method that make it a particular instrument.
///
/// Everything that may drift, or change while one instrument becomes another, is here. A method
/// ignores the settings it has no use for. What a note takes from the profile when it starts, it
/// keeps: its level, envelope, partials and detune. The rest also shapes notes that already sound.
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

    /// What the sound consists of before the filter.
    pub partials: [Partial; PARTIALS],
    /// Distance in hertz between the tones that make up a partial, or the width of a band of noise.
    ///
    /// Sound sways or trembles at this rate. Keep it below 1, or for noise far above 10.
    pub detune: f32,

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

    /// How far partials swell and fade, each on its own, from 0 to 1.
    pub motion: f32,
    /// Seconds that such a swell lasts, about.
    pub motion_time: f32,
    /// Octaves by which the filter opens and closes again every four bars, in time with the beat.
    /// It is furthest closed on the first beat, where the bass and new chords come in.
    pub tide: f32,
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
        partials: harmonics(&[1.0]),
        detune: 0.0,
        cutoff: 20_000.0,
        resonance: 0.7,
        sweep: 0.0,
        sweep_time: 1.0,
        brightness: 0.5,
        motion: 0.0,
        motion_time: 30.0,
        tide: 0.0,
        width: 0.0,
        reverb_send: 0.0,
        echo_send: 0.0,
    };

    /// Octaves by which the tide opens the filter at a moment.
    pub(super) fn tide(&self, transport: Transport) -> f32 {
        // Even at the fastest tempo it takes eight seconds, far too slow to be heard as a pulse.
        const BARS: u32 = 4;
        -self.tide * (transport.phase(BARS) * TAU).cos() as f32
    }

    /// The filter as far open as the brightness says, and by some octaves more.
    pub(super) fn filter(&self, octaves: f32) -> LowPassResponse {
        /// Octaves that the filter opens while the brightness goes from 0 to 1.
        const BRIGHTNESS_RANGE: f32 = 3.0;
        let octaves = octaves + (self.brightness - 0.5) * BRIGHTNESS_RANGE;
        LowPassResponse::new(self.cutoff * octaves.exp2(), self.resonance)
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
}

/// Partials at whole multiples of the note, from their levels.
#[must_use]
pub const fn harmonics(levels: &[f32]) -> [Partial; PARTIALS] {
    let mut partials = [Partial::NONE; PARTIALS];
    let mut index = 0;
    while index < levels.len() {
        partials[index] = Partial::steady((index + 1) as f32, levels[index]);
        index += 1;
    }
    partials
}
