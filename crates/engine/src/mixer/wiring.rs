//! Where each bus leads, and which effects it has.

use super::routing::{BusId, Destination, Route, Routing};
use crate::{
    dsp::FLAT,
    effects::{
        EchoSettings, EffectSettings, FilterSettings, FilterShape, LimiterSettings, NoteValue,
        ReverbSettings, SaturationSettings, SlotSettings,
    },
    element::Element,
};

/// The connections and effects that are heard.
pub(super) const WIRING: Routing = Routing {
    bus,
    master: MASTER,
};

const fn bus(id: BusId) -> Route {
    match id {
        BusId::Element(element) => Route {
            effects: element_effects(element),
            destination: Destination::Master,
            sends: &[],
        },
        BusId::Reverb => Route {
            effects: REVERB,
            destination: Destination::Master,
            sends: &[],
        },
        BusId::Echo => Route {
            effects: ECHO,
            destination: Destination::Master,
            sends: &[(BusId::Reverb, 0.3)],
        },
    }
}

/// Deep bass would blur and pile up in the reverb and the echo.
const LOW_CUT: SlotSettings = SlotSettings::only(EffectSettings::Filter(FilterSettings {
    shape: FilterShape::HighPass,
    cutoff: 120.0,
    q: FLAT,
    steep: true,
}));

/// The shared reverb.
const REVERB: &[SlotSettings] = &[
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
const ECHO: &[SlotSettings] = &[
    LOW_CUT,
    SlotSettings::only(EffectSettings::Echo(EchoSettings {
        interval: NoteValue::Quarter,
        feedback: 0.45,
    })),
];

/// The finished mix. The saturation leaves normal levels almost alone and rounds what comes close
/// to full scale, so that the limiter has even less to do.
const MASTER: &[SlotSettings] = &[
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

const fn element_effects(element: Element) -> &'static [SlotSettings] {
    match element {
        Element::Drone | Element::Bass => LOW_ELEMENTS,
        _ => &[],
    }
}
