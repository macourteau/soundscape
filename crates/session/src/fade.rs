use soundscape_engine::audio::{BLOCK, Gain, StereoBlock};
use soundscape_sound::Quality;

use crate::playback::Playback;

/// A change from what was heard to what is heard next.
///
/// The two gains always add up to 1, so the output is never louder than the louder of the two.
#[derive(Debug)]
pub(crate) struct Fade {
    /// What was heard, or silence. It plays on without further control changes.
    from: Option<Playback>,
    done: u64,
    length: u64,
}

impl Fade {
    pub(crate) const fn new(from: Option<Playback>, length: u64) -> Self {
        Self {
            from,
            done: 0,
            length,
        }
    }

    /// Mixes the next block. Returns whether the fade goes on after it.
    pub(crate) fn mix(&mut self, next: &StereoBlock, output: &mut StereoBlock) -> bool {
        let start = self.gain();
        self.done += BLOCK as u64;
        let end = self.gain();
        output.clear();
        output.add(
            next,
            Gain {
                from: start,
                to: end,
            },
        );
        if let Some(playback) = &mut self.from {
            let gain = Gain {
                from: 1.0 - start,
                to: 1.0 - end,
            };
            output.add(playback.play(&[], Quality::Live), gain);
        }
        self.done < self.length
    }

    fn gain(&self) -> f32 {
        let progress = (self.done as f32 / self.length as f32).min(1.0);
        progress * progress * (3.0 - 2.0 * progress)
    }
}
