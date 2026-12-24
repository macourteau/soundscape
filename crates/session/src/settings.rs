//! Control values as lists of changes.

use std::mem::discriminant;

use serde::{Deserialize, Serialize};
use soundscape_engine::{
    element::Element,
    scenes::{Change, ControlChange, Controls, Course, Setting},
};

/// The changes that set every control to its value.
pub(crate) fn all(controls: &Controls) -> Vec<ControlChange> {
    // Named one by one, so that the compiler points here when there is another control.
    let Controls {
        levels,
        instruments,
        brightness,
        tempo,
        eventfulness,
        temperature,
        pulse,
        bass_style,
        key,
        mode,
        key_may_change,
        mode_may_change,
        reverb,
        echo,
    } = *controls;
    let levels = Element::ALL.map(|element| ControlChange::Level {
        element,
        range: levels[element],
    });
    let instruments = Element::ALL.map(|element| ControlChange::Instruments {
        element,
        allowed: instruments[element],
    });
    let others = [
        ControlChange::Brightness(brightness),
        ControlChange::Tempo(tempo),
        ControlChange::Eventfulness(eventfulness),
        ControlChange::Temperature(temperature),
        ControlChange::Pulse(pulse),
        ControlChange::BassStyle(bass_style),
        ControlChange::Key(key),
        ControlChange::Mode(mode),
        ControlChange::KeyMayChange(key_may_change),
        ControlChange::ModeMayChange(mode_may_change),
        ControlChange::Reverb(reverb),
        ControlChange::Echo(echo),
    ];
    [&levels[..], &instruments, &others].concat()
}

/// The changes with which anyone can set every control to its value.
pub(crate) fn portable(controls: &Controls) -> Vec<ControlChange> {
    let mut changes = all(controls);
    // An element without any instrument cannot be given that as a choice.
    changes.retain(|change| {
        !matches!(change, ControlChange::Instruments { allowed, .. } if allowed.is_empty())
    });
    changes
}

/// The changes that lead from one set of values to another.
pub(crate) fn between(from: &Controls, to: &Controls) -> Vec<ControlChange> {
    let pairs = all(from).into_iter().zip(all(to));
    pairs.filter_map(|(a, b)| (a != b).then_some(b)).collect()
}

/// Whether both changes set the same thing, at once or gradually.
pub(crate) fn same_target(a: &Change, b: &Change) -> bool {
    match (a, b) {
        (Change::Course(_), Change::Course(_)) => true,
        (Change::Set(a) | Change::Glide(a), Change::Set(b) | Change::Glide(b)) => {
            discriminant(a) == discriminant(b) && element(a) == element(b)
        }
        _ => false,
    }
}

const fn element(change: &ControlChange) -> Option<Element> {
    match change {
        ControlChange::Level { element, .. } | ControlChange::Instruments { element, .. } => {
            Some(*element)
        }
        _ => None,
    }
}

/// Everything that the listener has set, with the name of the scene it belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Settings {
    pub(crate) set: Setting,
    pub(crate) scene: Option<String>,
}

/// Something the listener did, with all that is needed to do it again at another moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Action {
    Control(ControlChange),
    Course(Course),
    /// Changes to a scene, or back from it.
    Scene(Settings),
}

impl Settings {
    /// These settings after some more actions.
    pub(crate) fn after(self, actions: Vec<Action>) -> Self {
        actions.into_iter().fold(self, |settings, action| {
            let Self { mut set, scene } = settings;
            match action {
                Action::Control(change) => {
                    let applied = set.controls.apply(change);
                    applied.expect("only valid changes are remembered");
                }
                Action::Course(course) => set.course = course,
                Action::Scene(settings) => return settings,
            }
            Self { set, scene }
        })
    }

    /// These settings for another moment. The music moves on from one place only, while staying
    /// near a chord is possible everywhere.
    pub(crate) fn elsewhere(mut self) -> Self {
        if let Course::MoveOn(_) = self.set.course {
            self.set.course = Course::Free;
        }
        self
    }
}

/// The changes that lead from one setting to another. `wrap` says how each control gets there.
pub(crate) fn changes(
    from: &Setting,
    to: &Setting,
    wrap: fn(ControlChange) -> Change,
) -> Vec<Change> {
    let controls = between(&from.controls, &to.controls).into_iter().map(wrap);
    let course = (from.course != to.course).then_some(Change::Course(to.course));
    controls.chain(course).collect()
}
