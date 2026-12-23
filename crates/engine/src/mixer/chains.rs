//! Which effects each bus has, and how they are set.

use crate::{
    dsp::state_variable::FLAT,
    effects::{
        EchoSettings, EffectSettings, FilterSettings, FilterShape, LimiterSettings, NoteValue,
        ReverbSettings, SaturationSettings, SlotSettings,
    },
    element::Element,
};

/// Deep bass would blur and pile up in the reverb and the echo.
const LOW_CUT: SlotSettings = SlotSettings::only(EffectSettings::Filter(FilterSettings {
    shape: FilterShape::HighPass,
    cutoff: 120.0,
    q: FLAT,
    steep: true,
}));

/// The shared reverb.
pub(super) const REVERB: &[SlotSettings] = &[
    LOW_CUT,
    SlotSettings::only(EffectSettings::Filter(FilterSettings {
        shape: FilterShape::LowPass,
        cutoff: 4_500.0,
        q: 0.6,
        steep: false,
    })),
    SlotSettings::only(EffectSettings::Reverb(ReverbSettings {
        low_decay: 6.0,
        decay: 8.0,
        high_decay: 2.0,
    })),
];

/// The shared echo.
pub(super) const ECHO: &[SlotSettings] = &[
    LOW_CUT,
    SlotSettings::only(EffectSettings::Echo(EchoSettings {
        interval: NoteValue::Quarter,
        feedback: 0.45,
    })),
];

/// The finished mix. The saturation leaves normal levels almost alone and rounds what comes close
/// to full scale, so that the limiter has even less to do.
pub(super) const MASTER: &[SlotSettings] = &[
    SlotSettings::only(EffectSettings::Saturation(SaturationSettings {
        drive: 0.5,
    })),
    SlotSettings::only(EffectSettings::Limiter(LimiterSettings {
        ceiling: 0.89,
        release: 1.0,
    })),
];

/// The elements that own the lowest range.
const LOW_ELEMENTS: &[SlotSettings] = &[SlotSettings::only(EffectSettings::MonoBass)];

/// The effects on the bus of an element.
pub(super) const fn element(element: Element) -> &'static [SlotSettings] {
    match element {
        Element::Drone | Element::Bass => LOW_ELEMENTS,
        _ => &[],
    }
}
