//! Plays the engine and carries out the listener's commands.
//!
//! The page and the command line both drive a [`Session`]: commands go in, and blocks of audio and
//! [`Update`]s come out.

use serde::{Deserialize, Serialize};
use soundscape_engine::{
    Engine,
    audio::StereoBlock,
    event::TimedEvent,
    scenes::{ControlChange, ControlError, Scene},
};

/// Something the listener asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum Command {
    /// Sets one control.
    SetControl(ControlChange),
}

/// Something the page should know about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum Update {
    /// The engine rendered this event. It is heard once playback reaches its time.
    Event(TimedEvent),
}

/// Why a command was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CommandError {
    /// The new value of a control is invalid.
    #[error(transparent)]
    Control(#[from] ControlError),
}

/// Live playback of one timeline.
#[derive(Debug)]
pub struct Session {
    engine: Engine,
    updates: Vec<Update>,
}

impl Session {
    /// A new timeline in this scene.
    #[must_use]
    pub fn new(seed: u32, scene: Scene) -> Self {
        Self {
            engine: Engine::new(seed, scene.controls()),
            updates: Vec::new(),
        }
    }

    /// Carries out a command. It takes effect in the next block.
    ///
    /// # Errors
    ///
    /// When the command is invalid. Nothing changes then.
    pub fn execute(&mut self, command: Command) -> Result<(), CommandError> {
        match command {
            Command::SetControl(change) => Ok(self.engine.apply(change)?),
        }
    }

    /// Produces the next block of live playback.
    pub fn render(&mut self) -> &StereoBlock {
        self.engine.render();
        let events = self.engine.events().iter().copied();
        self.updates.extend(events.map(Update::Event));
        self.engine.output()
    }

    /// Hands over everything that happened since the last call, in order.
    pub fn take_updates(&mut self) -> Vec<Update> {
        std::mem::take(&mut self.updates)
    }
}

#[cfg(test)]
mod tests {
    use soundscape_engine::{
        audio::BLOCK, element::Element, event::Event, instruments::InstrumentSet, time::Tempo,
    };

    use super::*;

    #[test]
    fn reports_each_event_once() {
        let mut session = Session::new(1, Scene::Everyday);
        session.render();
        let first = session.take_updates();
        assert!(first.iter().any(|update| matches!(
            update,
            Update::Event(TimedEvent {
                event: Event::NoteOn(_),
                ..
            })
        )));
        session.render();
        assert_eq!(session.take_updates().len(), 0);
    }

    #[test]
    fn command_takes_effect_in_the_next_block() {
        let mut session = Session::new(1, Scene::Everyday);
        session.render();
        session.take_updates();
        let command = Command::SetControl(ControlChange::Tempo(Tempo::MAX));
        assert_eq!(session.execute(command), Ok(()));
        session.render();
        let updates = session.take_updates();
        let Some(Update::Event(timed)) = updates.first() else {
            panic!("no tempo event");
        };
        assert_eq!(timed.time.0, BLOCK as u64);
        assert!(matches!(timed.event, Event::Tempo(_)));
    }

    #[test]
    fn invalid_command_changes_nothing() {
        let mut session = Session::new(1, Scene::Everyday);
        let mut untouched = Session::new(1, Scene::Everyday);
        let command = Command::SetControl(ControlChange::Instruments {
            element: Element::Drone,
            allowed: InstrumentSet::default(),
        });
        assert_eq!(
            session.execute(command),
            Err(CommandError::Control(ControlError::NoInstrument))
        );
        assert_eq!(session.render(), untouched.render());
        assert_eq!(session.take_updates(), untouched.take_updates());
    }
}
