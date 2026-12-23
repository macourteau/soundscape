use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::{
    audio::{BLOCK, Gain, SAMPLE_RATE, StereoBlock},
    effects::EffectChain,
    event::{Note, NoteId},
    instruments::{AnyInstrument, InstrumentId, Profile},
    music::Music,
};

/// Blocks in a quick fade: half a second.
const FADE: u16 = (SAMPLE_RATE as usize / BLOCK / 2) as u16;

/// An outgoing track is removed once its effects are quieter than this, 100 dB below full scale.
const SILENT: f32 = 1e-5;

/// One running instrument with its own effects.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Track {
    id: InstrumentId,
    instrument: AnyInstrument,
    effects: EffectChain,
    /// Blocks that remain of a quick fade, once one has begun.
    fade: Option<u16>,
    /// The sound of the current block, before the element's level.
    #[serde(skip)]
    pub(super) out: StereoBlock,
}

impl Track {
    pub(super) fn new(id: InstrumentId) -> Self {
        Self {
            id,
            instrument: id.build(),
            effects: EffectChain::new(id.definition().effects),
            fade: None,
            out: StereoBlock::SILENCE,
        }
    }

    pub(super) const fn profile(&self) -> &'static Profile {
        &self.id.definition().profile
    }

    pub(super) fn note_on(&mut self, note: Note, brightness: f32, music: &Music) {
        let profile = brightened(self.profile(), brightness);
        self.instrument.get_mut().note_on(note, &profile, music);
    }

    pub(super) fn note_off(&mut self, id: NoteId) {
        self.instrument.get_mut().note_off(id);
    }

    /// Renders part of the current block.
    pub(super) fn render(&mut self, part: Range<usize>, brightness: f32, music: &Music) {
        let profile = brightened(self.profile(), brightness);
        self.instrument
            .get_mut()
            .render(&profile, music, self.out.slice_mut(part));
    }

    /// Runs the finished block through the track's effects, and returns the gain at which it is
    /// to be heard.
    pub(super) fn finish_block(&mut self, music: &Music) -> Gain {
        self.effects.process(music, &mut self.out);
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

    /// Whether an outgoing track can be removed: as of the last block, it has faded out, or every
    /// note and the effects behind them have.
    pub(super) fn is_over(&self) -> bool {
        self.fade == Some(0) || self.instrument.get().is_silent() && self.out.peak() < SILENT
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
