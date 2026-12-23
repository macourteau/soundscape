//! Writes the music: the harmonic plan, the notes and the instruments that play them.
//!
//! Each part reads the harmony and the controls and adds its own events. To add one, write it next
//! to [`bass`] or [`turns`] and play it in [`Composer::compose`].

mod bass;
mod clock;
mod held;
mod line;
mod plan;
mod stage;
mod tonality;
mod turns;
mod voicing;

use serde::{Deserialize, Serialize};

use crate::{
    audio::BLOCK,
    chance::Chance,
    event::{Event, TimedEvent},
    scenes::{ControlChange, ControlError, Controls, MusicalControls},
    time::SampleTime,
};
use bass::Bass;
use clock::Clock;
use held::HeldParts;
use plan::{Harmony, Wishes};
use stage::{Players, Stage};
use turns::Turns;

/// Decides what is played, and when.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Composer {
    chance: Chance,
    /// None until the first block.
    score: Option<Score>,
    players: Players,
    held: HeldParts,
    bass: Bass,
    turns: Turns,
}

/// The beat and the harmony that every part follows.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Score {
    clock: Clock,
    harmony: Harmony,
}

impl Composer {
    /// A composer at the start of a timeline.
    #[must_use]
    pub fn new(chance: Chance) -> Self {
        Self {
            chance,
            score: None,
            players: Players::default(),
            held: HeldParts::default(),
            bass: Bass::default(),
            turns: Turns::default(),
        }
    }

    /// Adds the events of the block that starts at `start`, in the order they apply.
    ///
    /// Blocks are composed one after the other, without gaps. The first one begins with the tempo,
    /// the harmony and the instruments.
    pub fn compose(
        &mut self,
        start: SampleTime,
        controls: MusicalControls<'_>,
        events: &mut Vec<TimedEvent>,
    ) {
        let chance = self.chance;
        let wishes = Wishes::of(controls);
        let before = self.score;
        let Score { clock, mut harmony } = before.map_or_else(
            || {
                let clock = Clock {
                    time: start,
                    position: 0,
                    tempo: controls.tempo(),
                };
                Score {
                    clock,
                    harmony: Harmony::new(clock, wishes, chance),
                }
            },
            |score| Score {
                clock: score.clock.next_block(controls.tempo()),
                ..score
            },
        );
        debug_assert_eq!(clock.time, start, "blocks follow each other");
        harmony.follow(wishes, clock, chance);

        let mut stage = Stage {
            clock,
            controls,
            chance,
            harmony: &harmony,
            players: &mut self.players,
            events,
        };
        if before.is_none_or(|before| before.clock.tempo != clock.tempo) {
            stage.emit(start, Event::Tempo(clock.tempo));
        }
        let next_chord = harmony.change_in(clock).map(|step| step.start);
        let plan = harmony.plan(false);
        let replanned = before.is_none_or(|before| before.harmony.plan(false) != plan);
        if replanned && next_chord != Some(start) {
            stage.emit(start, Event::Harmony(plan));
        }
        if let Some(time) = next_chord {
            stage.emit(time, Event::Harmony(harmony.plan(true)));
        }

        self.held.play(&mut stage);
        self.bass.play(&mut stage);
        self.turns.play(&mut stage);

        harmony.advance(clock, chance);
        self.score = Some(Score { clock, harmony });
    }
}

/// Plays a timeline ahead, to show its notes before they are heard.
///
/// It gives exactly the events that follow, for as long as no other control changes than those it
/// is given. After any other change, start another one.
#[derive(Debug, Clone)]
pub struct Preview {
    composer: Composer,
    controls: Controls,
    /// Start of the next block to compose.
    time: SampleTime,
}

impl Preview {
    /// A preview of what `composer` will write from the block at `time` on.
    #[must_use]
    pub(crate) const fn new(composer: Composer, controls: Controls, time: SampleTime) -> Self {
        Self {
            composer,
            controls,
            time,
        }
    }

    /// Changes one control from the next block on.
    ///
    /// # Errors
    ///
    /// When the change is invalid. Nothing changes then.
    pub fn apply(&mut self, change: ControlChange) -> Result<(), ControlError> {
        self.controls.apply(change)
    }

    /// Adds the events of every block that starts before `end` and has not been given yet.
    pub fn advance(&mut self, end: SampleTime, events: &mut Vec<TimedEvent>) {
        while self.time < end {
            self.composer
                .compose(self.time, self.controls.musical(), events);
            self.time = self.time + BLOCK as u64;
        }
    }
}
