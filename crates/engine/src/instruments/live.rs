use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use super::{AnyInstrument, InstrumentId, Profile};
use crate::{
    audio::{BLOCK, StereoMut},
    chance::Chance,
    dsp::{Glide, WAVES, ease},
    event::{Note, NoteId},
    music::Music,
    time::{SampleTime, seconds},
};

/// Ticks for which the drifting settings stay as they are: 85 ms, in which they hardly move.
const TUNED_FOR: u64 = 32 * BLOCK as u64;

/// How much louder a note is at its accent, in decibels, and by how many octaves its filter is open
/// further.
const LOUDER: f32 = 2.0;
const BRIGHTER: f32 = 1.2;

/// Seconds that an accent takes. It is strongest after a seventh of them.
const ACCENT: f32 = 0.7;

/// The attack in seconds from which on a note gets the whole accent. A quick one is an accent by
/// itself.
const SOFT: f32 = 0.1;

/// Seconds in which a note gives way for each second of the attack of the next one. It is gone
/// before that has risen, which leaves a short dip between them, as where a finger comes back to
/// a string.
const GIVES_WAY: f32 = 0.6;

/// The same for a note at the pitch of the one before. Both are in step and add up more, so it
/// takes a quicker fall for a dip. Without one, they would be heard as a single long note.
const GIVES_WAY_TO_A_REPEAT: f32 = 0.3;

/// An instrument with the settings that it has at each moment.
///
/// They drift by themselves, follow the listener's brightness, and lead to another instrument while
/// it [turns](Turn) into that. They depend on nothing but the instruments, the seed and the time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveInstrument {
    instrument: AnyInstrument,
    /// How strong the accent of the last note is at this moment, up to about 1.
    accent: Glide,
    /// The settings at this moment of their drift. Computed again if they are missing.
    #[serde(skip)]
    tuned: Tuned,
}

/// How far one instrument has turned into another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    /// The one it was.
    pub from: InstrumentId,
    /// The one it becomes.
    pub into: InstrumentId,
    /// Share of the time that has passed, from 0 to 1.
    pub progress: f32,
}

impl Turn {
    /// An instrument that stays what it is.
    #[must_use]
    pub const fn none(id: InstrumentId) -> Self {
        Self {
            from: id,
            into: id,
            progress: 1.0,
        }
    }

    /// The settings at a moment of their drift.
    #[must_use]
    pub fn profile(self, chance: Chance, time: SampleTime) -> Profile {
        let profile_of = |id: InstrumentId| {
            let definition = id.definition();
            let place = |name: &str, period| {
                2.0 * chance.wander(definition.element, name, seconds(period), time) - 1.0
            };
            definition.profile.drifted(&definition.drift, place)
        };
        let profile = profile_of(self.into);
        if self.progress < 1.0 {
            profile_of(self.from).blend(&profile, ease(self.progress))
        } else {
            profile
        }
    }
}

/// A profile and the stretch of [`TUNED_FOR`] ticks that it is for.
#[derive(Debug, Clone)]
struct Tuned {
    stretch: Option<u64>,
    profile: Profile,
}

impl Default for Tuned {
    fn default() -> Self {
        Self {
            stretch: None,
            profile: Profile::PLAIN,
        }
    }
}

impl LiveInstrument {
    /// A silent instrument, which has to be [tuned](Self::tune) before it plays.
    ///
    /// The first one computes what all instruments share, which allocates memory. Nothing else here
    /// does.
    #[must_use]
    pub fn new(id: InstrumentId) -> Self {
        LazyLock::force(&WAVES);
        Self {
            instrument: id.build(),
            accent: Glide::default(),
            tuned: Tuned::default(),
        }
    }

    /// Lets the settings drift to where they are at a moment, for every block that it plays. `turn`
    /// says how far the instrument has turned into another one at the time that it is given.
    pub fn tune(&mut self, chance: Chance, now: SampleTime, turn: impl FnOnce(SampleTime) -> Turn) {
        let stretch = now.0 / TUNED_FOR;
        if self.tuned.stretch == Some(stretch) {
            return;
        }
        let time = SampleTime(stretch * TUNED_FOR);
        self.tuned = Tuned {
            stretch: Some(stretch),
            profile: turn(time).profile(chance, time),
        };
    }

    /// Computes the settings again if they were for a stretch after this moment, at which something
    /// has changed.
    pub(crate) fn changed_at(&mut self, time: SampleTime) {
        self.tuned
            .stretch
            .take_if(|stretch| time.0 / TUNED_FOR < *stretch);
    }

    /// Takes the settings of another one at this moment.
    pub(crate) fn tune_like(&mut self, other: &Self) {
        self.tuned = other.tuned.clone();
    }

    /// The settings that the next note gets.
    #[must_use]
    pub(crate) const fn profile(&self) -> &Profile {
        &self.tuned.profile
    }

    /// Starts a note on the next sample rendered. `brightness` is the listener's control.
    pub fn note_on(&mut self, note: Note, brightness: f32, music: &Music) {
        let profile = brightened(&self.tuned.profile, brightness);
        self.instrument.get_mut().note_on(note, &profile, music);
    }

    /// Releases a note. One that it does not play is ignored.
    pub fn note_off(&mut self, id: NoteId) {
        self.instrument.get_mut().note_off(id);
    }

    /// Seconds in which others give way to a note that starts here. `is_repeated` says whether it has
    /// the pitch of the one before.
    #[must_use]
    pub fn room_for_note(&self, is_repeated: bool) -> f32 {
        let share = if is_repeated {
            GIVES_WAY_TO_A_REPEAT
        } else {
            GIVES_WAY
        };
        share * self.tuned.profile.attack
    }

    /// Lets every note give way within this many seconds to one that starts now, here or on another
    /// instrument.
    pub fn give_way(&mut self, seconds: f32) {
        self.instrument.get_mut().give_way(seconds);
    }

    /// Accents the note that has just started, so that it is heard as one, even if the one before it
    /// had the same pitch. This is for notes that follow each other without a gap.
    pub fn accent(&mut self) {
        let softness = (self.tuned.profile.attack / SOFT).min(1.0);
        self.accent.push(softness, ACCENT);
    }

    /// Adds the next samples to `out`, which is at most one block long.
    pub fn render(&mut self, brightness: f32, music: &Music, out: StereoMut<'_>) {
        let mut profile = brightened(&self.tuned.profile, brightness);
        let accent = self.accent.towards(0.0, ACCENT, out.ticks);
        profile.level *= 10_f32.powf(accent * LOUDER / 20.0);
        profile.cutoff *= (accent * BRIGHTER).exp2();
        self.instrument.get_mut().render(&profile, music, out);
    }

    /// How far the sends to the short echoes are open, from 0 to 1: that to the steady one and that
    /// to the ping-pong one.
    #[must_use]
    pub(crate) fn short_echoes(&self) -> [f32; 2] {
        self.instrument.get().short_echoes()
    }

    /// Whether every note has faded.
    #[must_use]
    pub fn is_silent(&self) -> bool {
        self.instrument.get().is_silent()
    }
}

/// The profile with the listener's brightness control applied. At half, an instrument sounds as it
/// was designed.
fn brightened(profile: &Profile, control: f32) -> Profile {
    Profile {
        brightness: (profile.brightness + control - 0.5).clamp(0.0, 1.0),
        ..*profile
    }
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use super::*;

    #[test]
    fn settings_drift_slowly_between_their_limits() {
        let settings = |id: InstrumentId| -> Vec<Profile> {
            let chance = Chance::new(1);
            let mut instrument = LiveInstrument::new(id);
            let profile = |second| {
                let now = SampleTime(seconds(second));
                instrument.tune(chance, now, |_| Turn::none(id));
                *instrument.profile()
            };
            (0..3600).map(profile).collect()
        };
        let check = |settings: &[f32], limits: Range<f32>| {
            let width = limits.end - limits.start;
            let low = settings.iter().copied().fold(f32::MAX, f32::min);
            let high = settings.iter().copied().fold(f32::MIN, f32::max);
            assert!(limits.contains(&low) && limits.contains(&high));
            assert!(high - low > width * 0.7, "{low} to {high} of {limits:?}");
            let fastest = settings.windows(2).map(|w| (w[1] - w[0]).abs());
            assert!(fastest.fold(0.0, f32::max) < width * 0.025);
        };
        let noise = settings(InstrumentId::Brown).into_iter();
        check(&noise.map(|p| p.slope).collect::<Vec<_>>(), 0.65..1.05);
        let bass = settings(InstrumentId::Round);
        let longer = |limit: f32| limit.exp2();
        let releases: Vec<_> = bass.iter().map(|p| p.release).collect();
        check(&releases, 1.8 * longer(-0.5)..1.8 * longer(0.5));
        let attacks: Vec<_> = bass.iter().map(|p| p.attack).collect();
        check(&attacks, 0.15 * longer(-0.8)..0.15 * longer(0.8));
        assert!(bass.iter().all(|p| p.motion <= 0.0 && p.tide <= 0.0));
        let drone = settings(InstrumentId::SlowOrgan);
        let tides: Vec<_> = drone.iter().map(|p| p.tide).collect();
        check(&tides, 0.1..0.7);
        let motions: Vec<_> = drone.iter().map(|p| p.motion).collect();
        check(&motions, 0.4..0.7);
        assert!(drone.iter().all(|p| (p.cutoff - 700.0).abs() < 1e-3));

        // Sometimes the bells echo more than usual and sometimes the leads.
        let [bells, leads] = [InstrumentId::SmallGlass, InstrumentId::SoftPluck].map(|id| {
            let usual = id.definition().profile.echo_send;
            let sends: Vec<_> = settings(id).iter().map(|p| p.echo_send / usual).collect();
            check(&sends, longer(-0.7)..longer(0.7));
            sends
        });
        for (more, less) in [(&bells, &leads), (&leads, &bells)] {
            let mut pairs = more.iter().zip(less);
            assert!(pairs.any(|(more, less)| more / less > 1.2));
        }
    }
}
