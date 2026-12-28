use std::{mem, ops::Range};

use serde::{Deserialize, Serialize};

use super::BusId;
use crate::{
    audio::{BLOCK, Gain, Rate, SAMPLE_RATE, StereoBlock},
    chance::Chance,
    dsp::{Glide, StereoDelay, ease},
    effects::{EffectChain, SlotSettings, total_latency},
    event::{Note, NoteId},
    instruments::{AnyInstrument, InstrumentId, MORPH, Profile},
    music::Music,
    time::{SampleTime, seconds},
};

/// Blocks in a quick fade: half a second.
const FADE: u16 = (SAMPLE_RATE as usize / BLOCK / 2) as u16;

/// An outgoing track is removed once its effects are quieter than this, 100 dB below full scale.
const SILENT: f32 = 1e-5;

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

/// One running instrument with its own effects.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Track {
    pub(super) id: InstrumentId,
    /// The instrument it was before, while it still turns into another one.
    morph: Option<Morph>,
    instrument: AnyInstrument,
    effects: EffectChain,
    /// Makes the track as late as the latest one.
    align: StereoDelay,
    /// Whether the long echo gets its notes.
    pub(super) feeds_long_echo: bool,
    /// How far the instrument opens the sends to the short echoes at the end of the block.
    short_echoes: [f32; 2],
    /// How strong the accent of the last note is at this moment, up to about 1.
    accent: Glide,
    /// Blocks that remain of a quick fade, once one has begun.
    fade: Option<u16>,
    /// Whether nothing was heard after the effects in the last block.
    was_silent: bool,
    /// The settings at this moment of their drift. Computed again if they are
    /// missing.
    #[serde(skip)]
    tuned: Tuned,
    /// The sound of the current block, before the element's level.
    #[serde(skip)]
    pub(super) out: StereoBlock,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Morph {
    from: InstrumentId,
    start: SampleTime,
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

impl Track {
    /// A silent track that is ready to be played.
    pub(super) fn new(id: InstrumentId, chance: Chance, music: &Music) -> Self {
        let mut track = Self::on(id, music.rate);
        let now = music.transport.time();
        track.out.silence(music.rate.block(now));
        track.tune(chance, now);
        track
    }

    fn on(id: InstrumentId, rate: Rate) -> Self {
        Self::with_effects(id, id.definition().effects, Self::latency(rate), rate)
    }

    /// Samples by which every track is late. It is that of the instrument whose effects look ahead
    /// the furthest, playing or not, so that a change of instrument shifts nothing.
    pub(super) fn latency(rate: Rate) -> usize {
        let latencies = InstrumentId::ALL.map(|id| total_latency(id.definition().effects, rate));
        latencies.into_iter().max().unwrap_or(0)
    }

    fn with_effects(
        id: InstrumentId,
        effects: &[SlotSettings],
        latency: usize,
        rate: Rate,
    ) -> Self {
        let instrument = id.build();
        Self {
            id,
            morph: None,
            short_echoes: instrument.get().short_echoes(),
            instrument,
            effects: EffectChain::new(effects, rate),
            align: StereoDelay::new(latency - total_latency(effects, rate)),
            feeds_long_echo: false,
            accent: Glide::default(),
            fade: None,
            was_silent: true,
            tuned: Tuned::default(),
            out: StereoBlock::SILENCE,
        }
    }

    /// A silent track that plays on for this one, on the same instrument.
    pub(super) fn successor(&self, rate: Rate) -> Self {
        let mut track = Self::on(self.id, rate);
        track.out.silence(self.out.left.len());
        track.morph = self.morph;
        track.tuned = self.tuned.clone();
        track
    }

    /// Buses that get a copy of the block, and at what gain.
    pub(super) fn sends(&mut self) -> [(BusId, Gain); 4] {
        let profile = &self.tuned.profile;
        let before = mem::replace(&mut self.short_echoes, self.instrument.get().short_echoes());
        let [steady, ping_pong] = [0, 1].map(|index| Gain {
            from: before[index] * profile.echo_send,
            to: self.short_echoes[index] * profile.echo_send,
        });
        let long = if self.feeds_long_echo {
            profile.echo_send
        } else {
            0.0
        };
        [
            (BusId::Reverb, Gain::constant(profile.reverb_send)),
            (BusId::Echo, steady),
            (BusId::PingPongEcho, ping_pong),
            (BusId::LongEcho, Gain::constant(long)),
        ]
    }

    /// The instrument it plays, and the one that turns into it with the time at which that began.
    #[cfg(test)]
    pub(super) fn instruments(&self) -> (InstrumentId, Option<(InstrumentId, SampleTime)>) {
        (self.id, self.morph.map(|morph| (morph.from, morph.start)))
    }

    /// The settings that the next note gets.
    pub(super) const fn profile(&self) -> &Profile {
        &self.tuned.profile
    }

    /// Lets the settings drift to where they are in the block that starts now. They depend on
    /// nothing but the instruments, the seed and the time.
    pub(super) fn tune(&mut self, chance: Chance, now: SampleTime) {
        let stretch = now.0 / TUNED_FOR;
        if self.tuned.stretch == Some(stretch) {
            return;
        }
        let time = SampleTime(stretch * TUNED_FOR);
        let profile_of = |id: InstrumentId| {
            let definition = id.definition();
            let place = |name: &str, period| {
                2.0 * chance.wander(definition.element, name, seconds(period), time) - 1.0
            };
            definition.profile.drifted(&definition.drift, place)
        };
        let mut profile = profile_of(self.id);
        if let Some(Morph { from, start }) = self.morph {
            // The stretch may have begun before the morph.
            let progress = time.0.saturating_sub(start.0) as f32 / MORPH as f32;
            if progress < 1.0 {
                profile = profile_of(from).blend(&profile, ease(progress));
            } else {
                self.morph = None;
            }
        }
        self.tuned = Tuned {
            stretch: Some(stretch),
            profile,
        };
    }

    /// Turns the track into another instrument of the same kind over [`MORPH`], along with the notes
    /// that sound. If that began a while ago, [`tune`](Self::tune) brings it to where it is.
    pub(super) fn morph_into(&mut self, id: InstrumentId, start: SampleTime) {
        debug_assert!(
            id.resembles(self.id),
            "{:?} cannot turn into {id:?}",
            self.id
        );
        self.morph = Some(Morph {
            from: self.id,
            start,
        });
        self.id = id;
        // One that starts now changes nothing until the next stretch. One that began earlier has
        // moved the settings already.
        self.tuned
            .stretch
            .take_if(|stretch| start.0 / TUNED_FOR < *stretch);
    }

    pub(super) fn note_on(&mut self, note: Note, brightness: f32, music: &Music) {
        let profile = brightened(&self.tuned.profile, brightness);
        self.instrument.get_mut().note_on(note, &profile, music);
    }

    /// Lets every note give way within this many seconds to one that starts now, on this track or
    /// another.
    pub(super) fn give_way(&mut self, seconds: f32) {
        self.instrument.get_mut().give_way(seconds);
    }

    /// Accents the note that has just started, so that it is heard as one, even if the one before it
    /// had the same pitch. This is for notes that follow each other without a gap.
    pub(super) fn accent(&mut self) {
        let softness = (self.tuned.profile.attack / SOFT).min(1.0);
        self.accent.push(softness, ACCENT);
    }

    pub(super) fn note_off(&mut self, id: NoteId) {
        self.instrument.get_mut().note_off(id);
    }

    /// Renders the part of the current block that lasts for some ticks.
    pub(super) fn render(
        &mut self,
        part: Range<usize>,
        ticks: usize,
        brightness: f32,
        music: &Music,
    ) {
        let mut profile = brightened(&self.tuned.profile, brightness);
        let accent = self.accent.towards(0.0, ACCENT, ticks);
        profile.level *= 10_f32.powf(accent * LOUDER / 20.0);
        profile.cutoff *= (accent * BRIGHTER).exp2();
        self.instrument
            .get_mut()
            .render(&profile, music, self.out.slice_mut(part, ticks));
    }

    /// Runs the finished block through the track's effects, and returns the gain at which it is
    /// to be heard.
    pub(super) fn finish_block(&mut self, music: &Music) -> Gain {
        self.effects.process(music, &mut self.out);
        self.align.process(&mut self.out);
        self.was_silent = self.out.peak() < SILENT;
        // The instrument has written to the block, so nobody knows yet that it is empty. The buses
        // that get it then have nothing to add.
        if self.was_silent && self.out.is_silent() {
            self.out.clear();
        }
        let Some(remaining) = &mut self.fade else {
            return Gain::constant(1.0);
        };
        let from = f32::from(*remaining) / f32::from(FADE);
        *remaining = remaining.saturating_sub(1);
        let to = f32::from(*remaining) / f32::from(FADE);
        Gain { from, to }
    }

    /// Fades the track out quickly, whatever it still plays. A fade that has begun goes on.
    pub(super) fn fade_out(&mut self) {
        self.fade.get_or_insert(FADE);
    }

    pub(super) const fn is_fading_out(&self) -> bool {
        self.fade.is_some()
    }

    /// Whether an outgoing track can be removed: as of the last block, it has faded out, or every
    /// note and the effects behind them have. One that still turns into another instrument stays, so
    /// that it goes on with that if it comes back, whether or not it could still be heard.
    pub(super) fn is_over(&self) -> bool {
        let is_silent = self.instrument.get().is_silent() && self.was_silent;
        self.fade == Some(0) || is_silent && self.morph.is_none()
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
    use super::*;
    use crate::{
        effects::{EffectSettings, LimiterSettings, ReverbSettings},
        element::Element,
        event::Velocity,
        harmony::Pitch,
    };

    #[test]
    fn settings_drift_slowly_between_their_limits() {
        let settings = |id: InstrumentId| -> Vec<Profile> {
            let chance = Chance::new(1);
            let mut track = Track::new(id, chance, &Music::default());
            let profile = |second| {
                track.tune(chance, SampleTime(seconds(second)));
                track.tuned.profile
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

    #[test]
    fn restored_track_ends_when_its_own_effects_have_rung_out() {
        let reverb = SlotSettings::only(EffectSettings::Reverb(ReverbSettings {
            low_decay: 1.0,
            decay: 1.0,
            high_decay: 0.5,
        }));
        let music = Music::default();
        let mut track = Track::with_effects(InstrumentId::Rubber, &[reverb], 0, Rate::CLOCK);
        track.tune(Chance::new(1), SampleTime(0));
        let note = Note {
            id: NoteId(1),
            element: Element::Bass,
            pitch: Pitch(45),
            velocity: Velocity(100),
        };
        track.note_on(note, 0.5, &music);
        let mut ringing = 0;
        for block in 0.. {
            if block == 300 {
                track.note_off(note.id);
            }
            track.out.clear();
            track.render(0..BLOCK, BLOCK, 0.5, &music);
            track.finish_block(&music);
            let bytes = postcard::to_allocvec(&track).expect("a track can be written");
            let restored: Track = postcard::from_bytes(&bytes).expect("a valid copy");
            assert_eq!(restored.is_over(), track.is_over());
            if track.is_over() {
                break;
            }
            ringing += usize::from(track.instrument.get().is_silent());
        }
        assert!(ringing > 20, "the reverb outlasts the note: {ringing}");
    }

    #[test]
    fn a_tail_that_is_only_quiet_is_still_passed_on() {
        let mut track = Track::new(InstrumentId::Rubber, Chance::new(1), &Music::default());
        track.out.right[5] = SILENT / 10.0;
        let quiet = track.out.clone();
        track.finish_block(&Music::default());
        assert_eq!(track.out, quiet);
        assert!(track.is_over());
    }

    #[test]
    fn tracks_are_equally_late_whatever_their_effects() {
        // Far below its ceiling, a limiter does nothing but look ahead.
        let limiter = SlotSettings::only(EffectSettings::Limiter(LimiterSettings {
            boost: 1.0,
            ceiling: 1_000.0,
            release: 1.0,
        }));
        let latency = 2 * limiter.effect.latency() + 5;
        let heard = [&[][..], &[limiter], &[limiter, limiter]].map(|effects| {
            let mut track =
                Track::with_effects(InstrumentId::Rubber, effects, latency, Rate::CLOCK);
            track.tune(Chance::new(1), SampleTime(0));
            let note = Note {
                id: NoteId(1),
                element: Element::Bass,
                pitch: Pitch(45),
                velocity: Velocity(100),
            };
            track.note_on(note, 0.5, &Music::default());
            let mut heard: Vec<f32> = Vec::new();
            for _ in 0..20 {
                track.out.clear();
                track.render(0..BLOCK, BLOCK, 0.5, &Music::default());
                track.finish_block(&Music::default());
                heard.extend(&track.out.left);
            }
            heard
        });
        assert_eq!(heard[0].iter().position(|&s| s != 0.0), Some(latency));
        assert_eq!(heard[0], heard[1]);
        assert_eq!(heard[0], heard[2]);
    }
}
