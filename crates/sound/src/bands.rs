//! What the equalizer of each bus does.

use soundscape_engine::{
    chance::Chance, ear::ROOM_FOR_LEADS, element::Element, mixer::BusId, time::SampleTime,
};
use tonemill::{
    graph::NodeSpec,
    nodes::equalizer::{BANDS, FREQUENCY, GAIN, KIND, Kind, NAME, Q},
    parameter::Key,
    unit::{Decibels, Hertz, Plain},
};

use crate::{
    arrangement::Message,
    clock::SECOND,
    dial::Dial,
    echoes::{HighCut, LONG_CUT, SHORT_CUT},
    graph,
};

/// One band of an equalizer.
#[derive(Debug, Clone, Copy)]
enum Band {
    LowCut(LowCut),
    Moving(Moving),
    /// It yields to leads and bells where they are heard, as far as the [`yielding`](crate::yielding) says.
    RoomForLeads,
    HighCut(HighCut),
}

/// Takes away what is below a frequency.
///
/// Every element has one, so that no rumble gets into the mix that nobody meant to be there. It lies
/// at least an octave below the lowest tone that the element plays, where it takes less than 0.4 dB
/// from that tone. The composer decides how low an element plays, whatever its instrument, so the cut
/// belongs to the element: a change of instrument leaves it alone. What a single instrument has too
/// much of is cut inside it, as in the drums made of noise.
#[derive(Debug, Clone, Copy)]
struct LowCut {
    alone: f32,
    /// Where it goes while there is a bass.
    beside_bass: f32,
}

/// A wide band that wanders slowly, to give life to a held sound. It follows from the seed and the
/// time alone.
///
/// Frequency, gain and Q each go from one drawn place to the next, and take different times for it,
/// so that they never turn around together.
#[derive(Debug, Clone, Copy)]
struct Moving {
    kind: Kind,
    /// The frequency in the middle of its way.
    frequency: f32,
    /// Picks the way. Bands with other numbers go other ways.
    path: u16,
    /// Seconds from one place to the next for the frequency. The gain takes 1.3 times as long and Q
    /// 1.7 times.
    seconds: f32,
    /// How far the gain moves to either side, in decibels.
    gain: f32,
}

impl Moving {
    /// The Q in the middle of its way.
    const Q: f32 = 0.7;

    /// The frequency, the gain and the Q at a moment.
    fn place(&self, chance: Chance, time: SampleTime) -> [f32; 3] {
        let moved = |name, slower: f32| {
            let period = (f64::from(self.seconds * slower) * SECOND as f64) as u64;
            2.0 * chance.wander_along(self.path, name, period, time) - 1.0
        };
        [
            self.frequency * (0.8 * moved("band frequency", 1.0)).exp2(),
            self.gain * moved("band gain", 1.3),
            Self::Q * (0.3 * moved("band q", 1.7)).exp2(),
        ]
    }
}

const fn low_cut(frequency: f32) -> Band {
    low_cut_beside_bass(frequency, frequency)
}

const fn low_cut_beside_bass(alone: f32, beside_bass: f32) -> Band {
    Band::LowCut(LowCut { alone, beside_bass })
}

const fn moving(kind: Kind, frequency: f32, path: u16, seconds: f32, gain: f32) -> Band {
    Band::Moving(Moving {
        kind,
        frequency,
        path,
        seconds,
        gain,
    })
}

/// What the room loses.
const REVERB_CUT: HighCut = (Hertz(4_500.0), Plain(0.6));

/// The low cut of the leads.
const LEADS_CUT: Band = low_cut_beside_bass(130.0, 200.0);

fn bands(id: BusId) -> Vec<Band> {
    match id {
        BusId::Element(element) => bands_of(element),
        // Deep bass would blur and pile up in an echo or a room.
        BusId::Echo | BusId::PingPongEcho => {
            vec![low_cut(120.0), low_cut(120.0), Band::HighCut(SHORT_CUT)]
        }
        // It has the low cut of the leads, although they have no deep bass. The cut moves their lower
        // tones by up to an eighth of a cycle, and a repeat that is not moved as well would weaken a
        // tone that still rings.
        BusId::LongEcho => vec![LEADS_CUT, Band::HighCut(LONG_CUT)],
        // Pads and drones reach it with their lows, so it needs a cut like theirs.
        BusId::Reverb => vec![
            low_cut_beside_bass(120.0, 250.0),
            low_cut_beside_bass(120.0, 250.0),
            Band::HighCut(REVERB_CUT),
        ],
    }
}

fn bands_of(element: Element) -> Vec<Band> {
    match element {
        Element::Noise => vec![
            low_cut(20.0),
            moving(Kind::Bell, 900.0, 1, 18.0, 3.5),
            Band::RoomForLeads,
        ],
        // Half of its lowest note is A2.
        Element::TunedNoise => vec![
            low_cut_beside_bass(55.0, 300.0),
            moving(Kind::Bell, 1_000.0, 2, 24.0, 3.0),
            Band::RoomForLeads,
        ],
        // Without a bass it takes over the lowest range.
        Element::Drone => vec![
            low_cut_beside_bass(32.0, 250.0),
            moving(Kind::Bell, 450.0, 3, 32.0, 3.0),
        ],
        Element::Pads => vec![
            low_cut_beside_bass(70.0, 300.0),
            moving(Kind::Bell, 600.0, 4, 28.0, 3.0),
            moving(Kind::HighShelf, 2_500.0, 5, 36.0, 2.0),
            Band::RoomForLeads,
        ],
        // Percussion has it for its low drum.
        Element::Bass | Element::Percussion => vec![low_cut(20.0)],
        // The hum of a bell is an octave below its note.
        Element::Bells => vec![low_cut_beside_bass(95.0, 250.0)],
        Element::Leads => vec![LEADS_CUT],
    }
}

/// The decibels of loudness that the low cuts take from a bus when they go up for a bass.
pub(crate) const fn taken_by_bass(id: BusId) -> f32 {
    match id {
        BusId::Element(Element::TunedNoise) => 1.1,
        BusId::Element(Element::Drone) => 1.6,
        BusId::Element(Element::Pads) => 2.6,
        BusId::Element(Element::Bells) => 0.3,
        BusId::Element(Element::Leads) => 0.2,
        BusId::Reverb => 2.0,
        _ => 0.0,
    }
}

/// The gain with which a bus makes room for leads and bells, if it does.
pub(crate) fn room_for_leads(id: BusId) -> Option<Key<Decibels>> {
    let mut bands = bands(id).into_iter().zip(0..);
    let band = bands.find(|(band, _)| matches!(band, Band::RoomForLeads));
    band.map(|(_, at)| GAIN.at(at))
}

/// The equalizer of a bus. What moves in it comes from [`Movement`].
pub(crate) fn equalizer(id: BusId) -> NodeSpec {
    let bands = bands(id);
    let node = NodeSpec::new(NAME).with_setting(BANDS, bands.len() as u32);
    bands.into_iter().zip(0..).fold(node, |node, (band, at)| {
        let kind = match band {
            Band::LowCut(_) => Kind::LowCut12,
            Band::Moving(moving) => moving.kind,
            Band::RoomForLeads => Kind::Bell,
            Band::HighCut(_) => Kind::HighCut12,
        };
        let node = node.with_value(KIND.at(at), kind);
        match band {
            Band::LowCut(_) | Band::Moving(_) => node,
            Band::RoomForLeads => node
                .with_value(FREQUENCY.at(at), Hertz(f64::from(ROOM_FOR_LEADS.0)))
                .with_value(Q.at(at), Plain(f64::from(ROOM_FOR_LEADS.1))),
            Band::HighCut((frequency, q)) => node
                .with_value(FREQUENCY.at(at), frequency)
                .with_value(Q.at(at), q),
        }
    })
}

/// What moves in the equalizer of a bus.
#[derive(Debug)]
pub(crate) struct Movement(Vec<Mover>);

#[derive(Debug)]
enum Mover {
    LowCut(LowCut, Dial),
    Moving(Moving, [Dial; 3]),
}

impl Movement {
    pub(crate) fn of(id: BusId) -> Self {
        let node = graph::equalized(id);
        let movers = bands(id).into_iter().zip(0..);
        let movers = movers.filter_map(|(band, at)| match band {
            Band::LowCut(cut) => Some(Mover::LowCut(cut, Dial::hertz(node, FREQUENCY.at(at)))),
            Band::Moving(moving) => {
                let dials = [
                    Dial::hertz(node, FREQUENCY.at(at)),
                    Dial::decibels(node, GAIN.at(at)),
                    Dial::plain(node, Q.at(at)),
                ];
                Some(Mover::Moving(moving, dials))
            }
            Band::RoomForLeads | Band::HighCut(_) => None,
        });
        Self(movers.collect())
    }

    /// Goes on to a moment. `bass` says how far the low cuts are up, from 0 to 1.
    pub(crate) fn follow(
        &mut self,
        chance: Chance,
        time: SampleTime,
        bass: f32,
        mut send: impl FnMut(Message),
    ) {
        for mover in &mut self.0 {
            match mover {
                Mover::LowCut(cut, dial) => {
                    let frequency = cut.alone * (cut.beside_bass / cut.alone).powf(bass);
                    dial.set(frequency).into_iter().for_each(&mut send);
                }
                Mover::Moving(moving, dials) => {
                    let place = moving.place(chance, time);
                    let messages = dials
                        .iter_mut()
                        .zip(place)
                        .filter_map(|(d, value)| d.set(value));
                    messages.for_each(&mut send);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moving_band_wanders_slowly_within_its_limits_and_goes_its_own_way() {
        let band = Moving {
            kind: Kind::Bell,
            frequency: 600.0,
            path: 4,
            seconds: 30.0,
            gain: 3.0,
        };
        // Octaves, decibels and octaves away from the middle, second by second.
        let ways = |band: &Moving, seed| {
            let places: Vec<_> = (0..3600)
                .map(|second| {
                    let [frequency, gain, q] =
                        band.place(Chance::new(seed), SampleTime(second * SECOND));
                    [(frequency / 600.0).log2(), gain, (q / Moving::Q).log2()]
                })
                .collect();
            [0, 1, 2].map(|what| places.iter().map(|place| place[what]).collect::<Vec<_>>())
        };
        let furthest = |way: &[f32]| way.iter().fold(0.0, |most: f32, at| most.max(at.abs()));
        let moved = ways(&band, 1);
        for (way, (limit, seconds)) in moved.iter().zip([(0.8, 30.0), (3.0, 39.0), (0.3, 51.0)]) {
            let most = furthest(way);
            assert!((0.9..1.001).contains(&(most / limit)), "{most} of {limit}");
            // From one end to the other it takes at least the seconds that are set.
            let steps: Vec<_> = way.windows(2).map(|pair| pair[1] - pair[0]).collect();
            assert!(furthest(&steps) < 2.0 * limit * 1.6 / seconds);
        }
        for other in [ways(&band, 2), ways(&Moving { path: 5, ..band }, 1)] {
            for (way, other) in moved.iter().zip(other) {
                let apart: Vec<_> = way.iter().zip(other).map(|(a, b)| a - b).collect();
                assert!(furthest(&apart) > 0.5 * furthest(way));
            }
        }
    }
}
