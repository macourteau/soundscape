//! Control values as lists of changes.

use std::mem::discriminant;

use soundscape_engine::{
    element::Element,
    scenes::{ControlChange, Controls},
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

/// The changes that lead from one set of values to another.
pub(crate) fn between(from: &Controls, to: &Controls) -> Vec<ControlChange> {
    let pairs = all(from).into_iter().zip(all(to));
    pairs.filter_map(|(a, b)| (a != b).then_some(b)).collect()
}

/// Whether both changes set the same control.
pub(crate) fn same_control(a: &ControlChange, b: &ControlChange) -> bool {
    discriminant(a) == discriminant(b) && element(a) == element(b)
}

const fn element(change: &ControlChange) -> Option<Element> {
    match change {
        ControlChange::Level { element, .. } | ControlChange::Instruments { element, .. } => {
            Some(*element)
        }
        _ => None,
    }
}
