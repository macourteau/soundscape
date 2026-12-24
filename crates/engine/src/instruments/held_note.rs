use serde::{Deserialize, Serialize};

use super::Profile;
use crate::{
    dsp::{Adsr, Envelope},
    event::{Note, NoteId},
};

/// What one voice plays: a note and its level over time.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(super) struct HeldNote {
    /// None once the note is released.
    id: Option<NoteId>,
    envelope: Envelope,
    /// How hard the note is played.
    strength: f32,
}

impl HeldNote {
    /// Starts a note from the present level, so that a voice can be taken over without a click.
    pub(super) fn start(&mut self, note: Note, profile: &Profile) {
        self.id = Some(note.id);
        self.strength = note.velocity.gain();
        self.envelope.start(Adsr {
            attack: profile.attack,
            decay: profile.decay,
            sustain: profile.sustain,
            release: profile.release,
        });
    }

    /// Releases the note, if it is this one.
    pub(super) fn release(&mut self, id: NoteId) {
        if self.id == Some(id) {
            self.id = None;
            self.envelope.release();
        }
    }

    /// Moves on by some samples and returns the level then. The note follows the level and the
    /// sustain of the profile, because it may be held for as long as a morph takes.
    pub(super) fn advance(&mut self, profile: &Profile, samples: usize) -> f32 {
        self.envelope.hold_at(profile.sustain);
        self.envelope.advance(samples) * self.strength * profile.level
    }

    /// The level as a share of that at the top of the envelope.
    pub(super) const fn height(&self) -> f32 {
        self.envelope.level()
    }

    pub(super) fn is_silent(&self) -> bool {
        self.envelope.is_silent()
    }

    /// How much would be lost if another note took this voice. Any held note that still sounds
    /// counts more than any released one.
    pub(super) fn weight(&self) -> f32 {
        let held = self.id.is_some() && !self.is_silent();
        self.height() + if held { 2.0 } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{element::Element, event::Velocity, harmony::Pitch};

    const NOTE: Note = Note {
        id: NoteId(1),
        element: Element::Pads,
        pitch: Pitch(60),
        velocity: Velocity(127),
    };

    #[test]
    fn only_its_own_release_ends_it() {
        let mut held = HeldNote::default();
        assert!(held.is_silent());
        held.start(NOTE, &Profile::PLAIN);
        held.advance(&Profile::PLAIN, 48_000);
        held.release(NoteId(2));
        assert!((held.advance(&Profile::PLAIN, 48_000) - 1.0).abs() < 1e-3);
        held.release(NOTE.id);
        assert!(held.advance(&Profile::PLAIN, 48_000) < 0.01);
    }

    #[test]
    fn held_notes_outweigh_released_ones_until_they_have_faded() {
        let mut held = HeldNote::default();
        let fading = Profile {
            sustain: 0.0,
            ..Profile::PLAIN
        };
        held.start(NOTE, &fading);
        let mut released = HeldNote::default();
        released.start(NOTE, &Profile::PLAIN);
        released.advance(&Profile::PLAIN, 4800);
        released.release(NOTE.id);
        assert!(held.weight() > released.weight());
        held.advance(&fading, 4800);
        for _ in 0..5 {
            held.advance(&fading, 48_000);
        }
        assert!(held.weight() < released.weight());
    }
}
