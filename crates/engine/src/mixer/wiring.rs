//! Where each bus leads, and which effects it has.

use std::f32::consts::TAU;

use super::{
    glue::GlueSettings,
    routing::{BusId, Destination, Route, Routing},
};
use crate::{
    dsp::FLAT,
    echo::ShortEcho,
    effects::{
        BandSettings, BandShape, BesideBass, CompressorSettings, EchoSettings, EffectSettings,
        EqualizerSettings, Lasting, LimiterSettings, LongEchoSettings, Movement, ReverbSettings,
        SaturationSettings, SlotSettings, Yielding,
    },
    element::Element,
};

/// The connections and effects that are heard.
pub(super) const WIRING: Routing = Routing {
    bus,
    glue: Some(GLUE),
    master: MASTER,
};

/// Makes everything breathe a little together, like the compressor on the mix of a console.
const GLUE: GlueSettings = GlueSettings {
    members: |_| true,
    low_cut: 100.0,
    memory: 20.0,
    compressor: CompressorSettings {
        threshold: -4.3,
        ratio: 1.5,
        knee: 6.0,
        attack: 0.03,
        release: 0.1,
        lasting: Some(Lasting {
            rise: 1.5,
            fall: 12.0,
        }),
        most: 5.0,
        make_up: 2.6,
    },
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

/// Takes the lows away gently.
const fn low_cut(frequency: f32) -> BandSettings {
    BandSettings::new(BandShape::HighPass, frequency, FLAT)
}

/// A low cut that goes up while there is a bass. The decibels make up for the loudness that it takes.
const fn low_cut_beside_bass(alone: f32, frequency: f32, gain: f32) -> BandSettings {
    BandSettings {
        beside_bass: Some(BesideBass { frequency, gain }),
        ..low_cut(alone)
    }
}

/// Deep bass would blur and pile up in the reverb and the echo. Two of these in a row cut it
/// steeply.
const LOW_CUT: BandSettings = low_cut(120.0);

/// A wide band that wanders slowly by up to so many decibels, to give life to a held sound.
const fn moving(
    shape: BandShape,
    frequency: f32,
    path: u16,
    seconds: f32,
    gain: f32,
) -> BandSettings {
    BandSettings {
        movement: Some(Movement {
            path,
            seconds,
            octaves: 0.8,
            gain,
            q: 0.3,
        }),
        ..BandSettings::new(shape, frequency, 0.7)
    }
}

/// An equalizer without a trim.
const fn equalizer(bands: &'static [BandSettings]) -> SlotSettings {
    SlotSettings::only(EffectSettings::Equalizer(EqualizerSettings {
        bands,
        trim: 0.0,
    }))
}

/// An equalizer that listens to the leads and the bells.
const fn making_room(bands: &'static [BandSettings]) -> SlotSettings {
    equalizer(bands).listening_to(&[
        BusId::Element(Element::Leads),
        BusId::Element(Element::Bells),
    ])
}

/// Where leads and bells have their notes and first overtones. It opens as softly as they swell, and
/// stays open through the rests of a phrase.
const ROOM_FOR_LEADS: BandSettings = BandSettings {
    yields: Some(Yielding {
        from: -48.0,
        to: -36.0,
        most: 3.0,
        attack: 0.15,
        release: 2.0,
    }),
    ..BandSettings::new(BandShape::Bell(0.0), 700.0, 0.6)
};

/// The low cut of the leads.
const LEADS_CUT: BandSettings = low_cut_beside_bass(130.0, 200.0, 0.2);

/// Takes high tones away gently.
const fn high_cut(frequency: f32) -> BandSettings {
    BandSettings::new(BandShape::LowPass, frequency, 0.6)
}

/// Pads and drones reach the reverb with their lows, so it needs a cut like theirs.
const REVERB_LOW_CUT: BandSettings = low_cut_beside_bass(120.0, 250.0, 1.0);

/// The shared reverb.
const REVERB: &[SlotSettings] = &[
    equalizer(&[REVERB_LOW_CUT, REVERB_LOW_CUT, high_cut(4_500.0)]),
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
        interval: ShortEcho::Steady.interval(),
        feedback: 0.45,
        lean: 0.0,
    })),
];
const PING_PONG_ECHO: &[SlotSettings] = &[
    equalizer(&[LOW_CUT, LOW_CUT]),
    SlotSettings::only(EffectSettings::Echo(EchoSettings {
        interval: ShortEcho::PingPong.interval(),
        feedback: 0.45,
        lean: 0.3,
    })),
];

/// The long echo, as dark as the others.
///
/// It has the low cut of the leads, although they have no deep bass. The cut moves their lower tones
/// by up to an eighth of a cycle, and a repeat that is not moved as well would weaken a tone that
/// still rings.
const LONG_ECHO_CUT: BandSettings = high_cut(2_000.0);
const LONG_ECHO: &[SlotSettings] = &[
    equalizer(&[LEADS_CUT, LONG_ECHO_CUT]),
    SlotSettings::only(EffectSettings::LongEcho(LongEchoSettings {
        levels: [1.0, 0.5, 0.25],
        // What a low-pass does to tones well below its frequency.
        late: 1.0 / (TAU * LONG_ECHO_CUT.frequency * LONG_ECHO_CUT.q),
    })),
];

/// The finished mix. The saturation leaves normal levels almost alone and rounds what comes close
/// to full scale, so that the limiter has even less to do. With many loud elements the mix
/// arrives quieter: see [`room`](super::level::room). The boost uses the room that the built-in
/// scenes leave below full scale. It comes after the saturation, so that it does not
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

/// The effects of an element's bus.
///
/// Every element has a low cut, so that no rumble gets into the mix that nobody meant to be there. It
/// lies at least an octave below the lowest tone that the element plays, where it takes less than
/// 0.4 dB from that tone. The composer decides how low an element plays, whatever its instrument, so
/// the cut belongs to the element: a change of instrument leaves it alone. What a single instrument
/// has too much of is cut inside it, as in the drums made of noise.
const fn element_effects(element: Element) -> &'static [SlotSettings] {
    const NOISE: &[SlotSettings] = &[making_room(&[
        low_cut(20.0),
        moving(BandShape::Bell(0.0), 900.0, 1, 18.0, 3.5),
        ROOM_FOR_LEADS,
    ])];
    // Half of its lowest note is A2.
    const TUNED_NOISE: &[SlotSettings] = &[making_room(&[
        low_cut_beside_bass(55.0, 300.0, 1.1),
        moving(BandShape::Bell(0.0), 1_000.0, 2, 24.0, 3.0),
        ROOM_FOR_LEADS,
    ])];
    // Without a bass it takes over the lowest range.
    const DRONE: &[SlotSettings] = &[
        MONO_BASS,
        equalizer(&[
            low_cut_beside_bass(32.0, 250.0, 1.6),
            moving(BandShape::Bell(0.0), 450.0, 3, 32.0, 3.0),
        ]),
    ];
    const PADS: &[SlotSettings] = &[making_room(&[
        low_cut_beside_bass(70.0, 300.0, 2.6),
        moving(BandShape::Bell(0.0), 600.0, 4, 28.0, 3.0),
        moving(BandShape::HighShelf(0.0), 2_500.0, 5, 36.0, 2.0),
        ROOM_FOR_LEADS,
    ])];
    const BASS: &[SlotSettings] = &[MONO_BASS, equalizer(&[low_cut(20.0)])];
    // The hum of a bell is an octave below its note.
    const BELLS: &[SlotSettings] = &[equalizer(&[low_cut_beside_bass(95.0, 250.0, 0.3)])];
    const LEADS: &[SlotSettings] = &[equalizer(&[LEADS_CUT])];
    // For its low drum.
    const PERCUSSION: &[SlotSettings] = &[equalizer(&[low_cut(20.0)])];
    match element {
        Element::Noise => NOISE,
        Element::TunedNoise => TUNED_NOISE,
        Element::Drone => DRONE,
        Element::Pads => PADS,
        Element::Bass => BASS,
        Element::Bells => BELLS,
        Element::Leads => LEADS,
        Element::Percussion => PERCUSSION,
    }
}

/// For the elements that own the lowest range.
const MONO_BASS: SlotSettings = SlotSettings::only(EffectSettings::MonoBass);
