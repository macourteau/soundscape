use std::{mem, ops::Range};

use serde::{Deserialize, Serialize};

use super::BusId;
use crate::{
    audio::{BLOCK, Gain, Rate, SAMPLE_RATE, StereoBlock},
    chance::Chance,
    dsp::StereoDelay,
    effects::{EffectChain, SlotSettings, total_latency},
    instruments::{InstrumentId, LiveInstrument, MORPH, Turn},
    music::Music,
    time::SampleTime,
};

/// Blocks in a quick fade: half a second.
const FADE: u16 = (SAMPLE_RATE as usize / BLOCK / 2) as u16;

/// An outgoing track is removed once its effects are quieter than this, 100 dB below full scale.
const SILENT: f32 = 1e-5;

/// One running instrument with its own effects.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Track {
    pub(super) id: InstrumentId,
    /// The instrument it was before, while it still turns into another one.
    morph: Option<Morph>,
    pub(super) instrument: LiveInstrument,
    effects: EffectChain,
    /// Makes the track as late as the latest one.
    align: StereoDelay,
    /// Whether the long echo gets its notes.
    pub(super) feeds_long_echo: bool,
    /// How far the instrument opens the sends to the short echoes at the end of the block.
    short_echoes: [f32; 2],
    /// Blocks that remain of a quick fade, once one has begun.
    fade: Option<u16>,
    /// Whether nothing was heard after the effects in the last block.
    was_silent: bool,
    /// The sound of the current block, before the element's level.
    #[serde(skip)]
    pub(super) out: StereoBlock,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Morph {
    from: InstrumentId,
    start: SampleTime,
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
        let instrument = LiveInstrument::new(id);
        Self {
            id,
            morph: None,
            short_echoes: instrument.short_echoes(),
            instrument,
            effects: EffectChain::new(effects, rate),
            align: StereoDelay::new(latency - total_latency(effects, rate)),
            feeds_long_echo: false,
            fade: None,
            was_silent: true,
            out: StereoBlock::SILENCE,
        }
    }

    /// A silent track that plays on for this one, on the same instrument.
    pub(super) fn successor(&self, rate: Rate) -> Self {
        let mut track = Self::on(self.id, rate);
        track.out.silence(self.out.left.len());
        track.morph = self.morph;
        track.instrument.tune_like(&self.instrument);
        track
    }

    /// Buses that get a copy of the block, and at what gain.
    pub(super) fn sends(&mut self) -> [(BusId, Gain); 4] {
        let profile = self.instrument.profile();
        let before = mem::replace(&mut self.short_echoes, self.instrument.short_echoes());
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

    /// Lets the settings drift to where they are in the block that starts now.
    pub(super) fn tune(&mut self, chance: Chance, now: SampleTime) {
        let (id, morph) = (self.id, &mut self.morph);
        self.instrument.tune(chance, now, |time| {
            // The stretch may have begun before the morph.
            let progress = |start: SampleTime| time.0.saturating_sub(start.0) as f32 / MORPH as f32;
            morph.take_if(|morph| progress(morph.start) >= 1.0);
            morph.map_or(Turn::none(id), |Morph { from, start }| Turn {
                from,
                into: id,
                progress: progress(start),
            })
        });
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
        self.instrument.changed_at(start);
    }

    /// Renders the part of the current block that lasts for some ticks.
    pub(super) fn render(
        &mut self,
        part: Range<usize>,
        ticks: usize,
        brightness: f32,
        music: &Music,
    ) {
        let out = self.out.slice_mut(part, ticks);
        self.instrument.render(brightness, music, out);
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
        let is_silent = self.instrument.is_silent() && self.was_silent;
        self.fade == Some(0) || is_silent && self.morph.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        effects::{EffectSettings, LimiterSettings, ReverbSettings},
        element::Element,
        event::{Note, NoteId, Velocity},
        harmony::Pitch,
    };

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
        track.instrument.note_on(note, 0.5, &music);
        let mut ringing = 0;
        for block in 0.. {
            if block == 300 {
                track.instrument.note_off(note.id);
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
            ringing += usize::from(track.instrument.is_silent());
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
            track.instrument.note_on(note, 0.5, &Music::default());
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
