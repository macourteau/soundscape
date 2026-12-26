//! Writes the music: the harmonic plan, the notes, the instruments that play them
//! and the echoes that repeat them.
//!
//! Each part reads the harmony and the controls and adds its own events. To add one, write it next
//! to [`bass`] or [`turns`] and play it in [`Composer::compose`].

mod bass;
mod cast;
mod echoes;
mod held;
mod line;
mod percussion;
mod plan;
mod stage;
mod tonality;
mod turns;
mod voicing;
mod way;

use serde::{Deserialize, Serialize};

use crate::{
    chance::Chance,
    event::{Event, TimedEvent},
    scenes::{Change, ControlError, MusicalControls, Steering},
    time::{SampleTime, Tempo},
    transport::Transport,
};
use bass::Bass;
use cast::{Cast, Turn};
use echoes::Echoes;
use held::HeldParts;
use percussion::Percussion;
use plan::{Harmony, Wishes};
use stage::Stage;
use turns::Turns;

/// The temperature of the default scene, in thousandths. The times in this module are for this one.
const USUAL_TEMPERATURE: u16 = 420;

/// Decides what is played, and when.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Composer {
    chance: Chance,
    /// None until the first block.
    score: Option<Score>,
    cast: Cast,
    /// The name of the next note.
    next_note: u32,
    held: HeldParts,
    bass: Bass,
    turns: Turns,
    percussion: Percussion,
    echoes: Echoes,
}

/// What every part follows.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Score {
    /// The tempo announced last.
    tempo: Tempo,
    harmony: Harmony,
}

impl Composer {
    /// A composer at the start of a timeline.
    #[must_use]
    pub fn new(chance: Chance) -> Self {
        Self {
            chance,
            score: None,
            cast: Cast::default(),
            next_note: 0,
            held: HeldParts::default(),
            bass: Bass::default(),
            turns: Turns::default(),
            percussion: Percussion::default(),
            echoes: Echoes::default(),
        }
    }

    /// Adds the events of the block that starts now, in the order they apply.
    ///
    /// Blocks are composed one after the other, without gaps. The first one begins with the tempo,
    /// the harmony and the instruments.
    pub fn compose(
        &mut self,
        now: Transport,
        controls: MusicalControls<'_>,
        events: &mut Vec<TimedEvent>,
    ) {
        let chance = self.chance;
        let wishes = Wishes::of(controls, now.time());
        let before = self.score;
        let start = now.time();
        let mut harmony =
            before.map_or_else(|| Harmony::new(now, wishes, chance), |score| score.harmony);
        harmony.follow(wishes, now, chance);
        let turns = self.cast.follow(start, controls, chance);

        let mut stage = Stage {
            now,
            controls,
            chance,
            harmony: &harmony,
            cast: &self.cast,
            next_note: &mut self.next_note,
            events,
        };
        let tempo = now.tempo();
        if before.is_none_or(|before| before.tempo != tempo) {
            stage.emit(start, Event::Tempo(tempo));
        }
        let next_chord = harmony.change_in(now).map(|step| step.start);
        let plan = harmony.plan(false);
        let replanned = before.is_none_or(|before| before.harmony.plan(false) != plan);
        if replanned && next_chord != Some(start) {
            stage.emit(start, Event::Harmony(plan));
        }
        if let Some(time) = next_chord {
            stage.emit(time, Event::Harmony(harmony.plan(true)));
        }
        for turn in turns.into_iter().flatten() {
            let Turn {
                element,
                instrument,
                gradual,
            } = turn;
            stage.emit(
                start,
                Event::Instrument {
                    element,
                    instrument,
                    gradual,
                },
            );
        }

        self.echoes.follow(&mut stage);
        self.held.play(&mut stage);
        self.bass.play(&mut stage);
        self.turns.play(&mut stage, &mut self.echoes);
        self.percussion.play(&mut stage);

        harmony.advance(now, chance);
        self.score = Some(Score { tempo, harmony });
    }
}

/// Plays a timeline ahead, to show its notes before they are heard.
///
/// It gives exactly the events that follow, for as long as no other control changes than those it
/// is given. After any other change, start another one.
#[derive(Debug, Clone)]
pub struct Preview {
    composer: Composer,
    steering: Steering,
    /// The end of the block composed last.
    transport: Transport,
}

impl Preview {
    /// A preview of what `composer` will write from here on.
    #[must_use]
    pub(crate) const fn new(composer: Composer, steering: Steering, transport: Transport) -> Self {
        Self {
            composer,
            steering,
            transport,
        }
    }

    /// Applies a change from the next block on.
    ///
    /// # Errors
    ///
    /// When the change is invalid. Nothing changes then.
    pub fn apply(&mut self, change: impl Into<Change>) -> Result<(), ControlError> {
        self.steering.apply(change.into(), self.transport.time())
    }

    /// Adds the events of every block that starts before `end` and has not been given yet.
    pub fn advance(&mut self, end: SampleTime, events: &mut Vec<TimedEvent>) {
        while self.transport.time() < end {
            let time = self.transport.time();
            self.steering.advance(time);
            let controls = self.steering.current(time);
            let now = self.transport.steer(controls.tempo);
            let controls = controls.musical(self.steering.set().course);
            self.composer.compose(now, controls, events);
            self.transport = now.after_block();
        }
    }
}
