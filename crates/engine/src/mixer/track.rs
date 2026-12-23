use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::{
    audio::StereoBlock,
    effects::EffectChain,
    event::{Note, NoteId},
    instruments::{AnyInstrument, InstrumentId, Profile},
    music::Music,
};

/// An outgoing track is removed once its effects are quieter than this, 100 dB below full scale.
const SILENT: f32 = 1e-5;

/// One running instrument with its own effects.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Track {
    id: InstrumentId,
    instrument: AnyInstrument,
    effects: EffectChain,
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

    /// Runs the finished block through the track's effects.
    pub(super) fn process_effects(&mut self, music: &Music) {
        self.effects.process(music, &mut self.out);
    }

    /// Whether every note and the effects behind them have faded, as of the last block.
    pub(super) fn is_silent(&self) -> bool {
        self.instrument.get().is_silent() && self.out.peak() < SILENT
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
