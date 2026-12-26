//! Carries sound from bus to bus, up to the master.

use serde::{Deserialize, Serialize};

use super::routing::{BusId, Destination, PerBus, Routing, RoutingLoop};
use crate::{
    audio::{Gain, Rate, StereoBlock},
    dsp::StereoDelay,
    effects::{EffectChain, total_latency},
    music::Music,
};

/// Every bus, connected as a [`Routing`] says.
///
/// Where paths of different latency meet, the earlier ones are delayed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Buses {
    /// In processing order: a bus only feeds later ones.
    list: Vec<Bus>,
    /// Where each one is in that order.
    places: PerBus<usize>,
    latency: usize,
    /// What arrives at the master.
    #[serde(skip)]
    pub(super) mix: StereoBlock,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Bus {
    id: BusId,
    /// Makes the tracks as late as the latest bus that feeds this one.
    align_tracks: StereoDelay,
    effects: EffectChain,
    sends: Vec<Send>,
    /// The place of the bus that gets the output, or none for the master.
    destination: Option<usize>,
    /// Makes the output as late as the latest input of its destination.
    align: StereoDelay,
    /// What tracks add.
    #[serde(skip)]
    tracks: StereoBlock,
    /// What other buses add.
    #[serde(skip)]
    input: StereoBlock,
    #[serde(skip)]
    out: StereoBlock,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Send {
    to: usize,
    level: f32,
    align: StereoDelay,
}

impl Buses {
    /// Silent buses, fed by tracks that are late by `track_latency` samples.
    pub(super) fn new(
        routing: &Routing,
        track_latency: usize,
        rate: Rate,
    ) -> Result<Self, RoutingLoop> {
        let order = routing.order()?;
        let mut places = PerBus::all(0);
        for (place, &id) in order.iter().enumerate() {
            places[id] = place;
        }

        // How late the input of each bus is, and its output. The order makes sure that the input is
        // final when the output is computed.
        let mut inputs = PerBus::all(track_latency);
        let mut outputs = PerBus::all(0);
        let mut master = track_latency;
        for &id in &order {
            let route = (routing.bus)(id);
            let output = inputs[id] + total_latency(route.effects, rate);
            outputs[id] = output;
            for &(to, _) in route.sends {
                inputs[to] = inputs[to].max(output);
            }
            match route.destination {
                Destination::Bus(to) => inputs[to] = inputs[to].max(output),
                Destination::Master => master = master.max(output),
            }
        }

        let list = order.iter().map(|&id| {
            let route = (routing.bus)(id);
            let output = outputs[id];
            let sends = route.sends.iter().map(|&(to, level)| Send {
                to: places[to],
                level,
                align: StereoDelay::new(inputs[to] - output),
            });
            let (destination, arrival) = match route.destination {
                Destination::Bus(to) => (Some(places[to]), inputs[to]),
                Destination::Master => (None, master),
            };
            Bus {
                id,
                align_tracks: StereoDelay::new(inputs[id] - track_latency),
                effects: EffectChain::new(route.effects, rate),
                sends: sends.collect(),
                destination,
                align: StereoDelay::new(arrival - output),
                tracks: StereoBlock::SILENCE,
                input: StereoBlock::SILENCE,
                out: StereoBlock::SILENCE,
            }
        });
        Ok(Self {
            list: list.collect(),
            places,
            latency: master,
            mix: StereoBlock::SILENCE,
        })
    }

    /// Samples by which the mix is late.
    pub(super) const fn latency(&self) -> usize {
        self.latency
    }

    /// Empties every bus for the next block, which has some number of samples.
    pub(super) fn start_block(&mut self, samples: usize) {
        self.mix.silence(samples);
        for bus in &mut self.list {
            bus.tracks.silence(samples);
            bus.input.silence(samples);
        }
    }

    /// Adds the sound of a track to a bus.
    pub(super) fn add_track(&mut self, to: BusId, sound: &StereoBlock, gain: Gain) {
        self.list[self.places[to]].tracks.add(sound, gain);
    }

    /// Runs what the tracks added through every bus. The levels are those behind the effects.
    pub(super) fn process(&mut self, music: &Music, levels: &PerBus<Gain>) {
        let unchanged = Gain::constant(1.0);
        for place in 0..self.list.len() {
            let (done, later) = self.list.split_at_mut(place + 1);
            let bus = &mut done[place];
            bus.align_tracks.process(&mut bus.tracks);
            bus.input.add(&bus.tracks, unchanged);
            bus.effects.process(music, &mut bus.input);
            bus.out.silence(bus.input.left.len());
            bus.out.add(&bus.input, levels[bus.id]);

            for send in &mut bus.sends {
                let mut copy = bus.out.clone();
                send.align.process(&mut copy);
                let to = &mut later[send.to - place - 1];
                to.input.add(&copy, Gain::constant(send.level));
            }
            bus.align.process(&mut bus.out);
            match bus.destination {
                Some(to) => later[to - place - 1].input.add(&bus.out, unchanged),
                None => self.mix.add(&bus.out, unchanged),
            }
        }
    }

    /// What a bus gave to its destination in the last block.
    pub(super) fn output(&self, id: BusId) -> &StereoBlock {
        &self.list[self.places[id]].out
    }

    /// The buses that lead to the master, whose outputs add up to the mix.
    pub(super) fn leading_to_master(&self) -> impl Iterator<Item = BusId> {
        let ids = BusId::all().map(|id| &self.list[self.places[id]]);
        ids.filter(|bus| bus.destination.is_none())
            .map(|bus| bus.id)
    }

    #[cfg(test)]
    pub(super) fn effects_mut(&mut self, id: BusId) -> &mut EffectChain {
        &mut self.list[self.places[id]].effects
    }
}
