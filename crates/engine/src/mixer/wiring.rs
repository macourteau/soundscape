//! Where each bus leads, and which effects it has.

use super::routing::{BusId, Destination, Route, Routing};
use crate::{
    dsp::FLAT,
    effects::{
        BandSettings, BandShape, EchoSettings, EffectSettings, EqualizerSettings, LimiterSettings,
        LongEchoSettings, NoteValue, ReverbSettings, SaturationSettings, SlotSettings,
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
        BusId::Echo => echo(ECHO),
        BusId::PingPongEcho => echo(PING_PONG_ECHO),
        BusId::LongEcho => echo(LONG_ECHO),
    }
}

/// An echo becomes part of the same room as everything else.
const fn echo(effects: &'static [SlotSettings]) -> Route {
    Route {
        effects,
        destination: Destination::Master,
        sends: &[(BusId::Reverb, 0.3)],
    }
}

/// Deep bass would blur and pile up in the reverb and the echo. Two of these in a row cut it
/// steeply.
const LOW_CUT: BandSettings = BandSettings {
    shape: BandShape::HighPass,
    frequency: 120.0,
    q: FLAT,
};

/// An equalizer without a trim.
const fn equalizer(bands: &'static [BandSettings]) -> SlotSettings {
    SlotSettings::only(EffectSettings::Equalizer(EqualizerSettings {
        bands,
        trim: 0.0,
    }))
}

/// Takes high tones away gently.
const fn high_cut(frequency: f32) -> BandSettings {
    BandSettings {
        shape: BandShape::LowPass,
        frequency,
        q: 0.6,
    }
}

/// The shared reverb.
const REVERB: &[SlotSettings] = &[
    equalizer(&[LOW_CUT, LOW_CUT, high_cut(4_500.0)]),
    SlotSettings::only(EffectSettings::Reverb(ReverbSettings {
        low_decay: 6.0,
        decay: 8.0,
        high_decay: 2.0,
    })),
];

/// The short echoes. Another one takes up to 192 KB of every snapshot.
const ECHO: &[SlotSettings] = &[
    equalizer(&[LOW_CUT, LOW_CUT]),
    SlotSettings::only(EffectSettings::Echo(EchoSettings {
        interval: NoteValue::Quarter,
        feedback: 0.45,
        lean: 0.0,
    })),
];
const PING_PONG_ECHO: &[SlotSettings] = &[
    equalizer(&[LOW_CUT, LOW_CUT]),
    SlotSettings::only(EffectSettings::Echo(EchoSettings {
        interval: NoteValue::DottedEighth,
        feedback: 0.45,
        lean: 0.3,
    })),
];

/// The long echo, as dark as the others. Bells and leads have no deep bass. Its first repeat is
/// louder, so that it peaks as high as the short echoes, whose repeats add up.
const LONG_ECHO: &[SlotSettings] = &[
    equalizer(&[high_cut(2_000.0)]),
    SlotSettings::only(EffectSettings::LongEcho(LongEchoSettings {
        levels: [2.0, 1.0, 0.5],
    })),
];

/// The finished mix. The saturation leaves normal levels almost alone and rounds what comes close
/// to full scale, so that the limiter has even less to do. The boost uses the room that the
/// built-in scenes leave below full scale. It comes after the saturation, so that it does not
/// change the tone.
const MASTER: &[SlotSettings] = &[
    SlotSettings::only(EffectSettings::Saturation(SaturationSettings {
        drive: 0.5,
    })),
    SlotSettings::only(EffectSettings::Limiter(LimiterSettings {
        boost: 2.0,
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
