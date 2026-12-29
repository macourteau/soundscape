//! Carries sound from bus to bus, up to the master.

use serde::{Deserialize, Serialize};

use super::{
    glue::Glue,
    routing::{BusId, Destination, PerBus, Route, Routing, RoutingLoop},
};
use crate::{
    audio::{Gain, Rate, StereoBlock},
    dsp::StereoDelay,
    effects::{EffectChain, latency_before, total_latency},
    music::Music,
};

/// Every bus, connected as a [`Routing`] says.
///
/// Where paths of different latency meet, the earlier ones are delayed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Buses {
    /// In processing order: a bus is only fed by earlier ones, and only listens to those.
    list: Vec<Bus>,
    /// Where each one is in that order.
    places: PerBus<usize>,
    glue: Option<Glue>,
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
    /// The effect slot there that listens to it. Without one, it becomes a part of what the bus
    /// plays.
    listener: Option<usize>,
    level: f32,
    align: StereoDelay,
}

/// Every effect of a bus that listens to another one: its slot, that bus, and how many samples later
/// than the input of the bus it hears its own sound.
fn listeners(route: &Route, rate: Rate) -> impl Iterator<Item = (usize, BusId, usize)> {
    let slots = route.effects.iter().enumerate();
    slots.flat_map(move |(slot, settings)| {
        let late = latency_before(route.effects, slot, rate);
        let heard = settings.listens_to.iter();
        heard.map(move |&source| (slot, source, late))
    })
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
        let mut outputs = PerBus::all(0_usize);
        let mut master = track_latency;
        for &id in &order {
            let route = (routing.bus)(id);
            // An effect that hears another bus before its own sound can wait for it. The other way
            // round, all that the bus plays has to.
            for (_, source, late) in listeners(&route, rate) {
                inputs[id] = inputs[id].max(outputs[source].saturating_sub(late));
            }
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
                listener: None,
                level,
                align: StereoDelay::new(inputs[to] - output),
            });
            let later = order[places[id] + 1..].iter();
            let sidechains = later.flat_map(|&to| {
                let route = (routing.bus)(to);
                let heard = listeners(&route, rate).filter(|&(_, source, _)| source == id);
                let sends = heard.map(|(slot, _, late)| Send {
                    to: places[to],
                    listener: Some(slot),
                    level: 1.0,
                    align: StereoDelay::new(inputs[to] + late - output),
                });
                sends.collect::<Vec<_>>()
            });
            let (destination, arrival) = match route.destination {
                Destination::Bus(to) => (Some(places[to]), inputs[to]),
                Destination::Master => (None, master),
            };
            Bus {
                id,
                align_tracks: StereoDelay::new(inputs[id] - track_latency),
                effects: EffectChain::new(route.effects, rate),
                sends: sends.chain(sidechains).collect(),
                destination,
                align: StereoDelay::new(arrival - output),
                tracks: StereoBlock::SILENCE,
                input: StereoBlock::SILENCE,
                out: StereoBlock::SILENCE,
            }
        });
        let is_part = |id| (routing.bus)(id).destination == Destination::Master;
        let glue = routing.glue.as_ref();
        Ok(Self {
            list: list.collect(),
            glue: glue.map(|settings| Glue::new(settings, is_part, rate)),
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
            bus.effects.start_block(samples);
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
            if let Some(glue) = &mut self.glue {
                glue.measure(bus.id, &bus.input);
            }
            bus.out.silence(bus.input.left.len());
            bus.out.add(&bus.input, levels[bus.id]);

            for send in &mut bus.sends {
                let to = &mut later[send.to - place - 1];
                let heard_by = match send.listener {
                    None => &mut to.input,
                    Some(slot) => to.effects.sidechain_mut(slot).expect("the slot listens"),
                };
                let level = Gain::constant(send.level);
                if send.align.is_empty() {
                    heard_by.add(&bus.out, level);
                } else {
                    let mut copy = bus.out.clone();
                    send.align.process(&mut copy);
                    heard_by.add(&copy, level);
                }
            }
            bus.align.process(&mut bus.out);
            if let Some(to) = bus.destination {
                later[to - place - 1].input.add(&bus.out, unchanged);
            }
        }
        if let Some(glue) = &mut self.glue {
            glue_together(glue, &mut self.list, levels);
        }
        for bus in self.list.iter().filter(|bus| bus.destination.is_none()) {
            self.mix.add(&bus.out, unchanged);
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

    #[cfg(any(test, feature = "test-sound"))]
    pub(super) fn remove_glue(&mut self) {
        self.glue = None;
    }

    #[cfg(test)]
    pub(super) const fn glue(&self) -> Option<&Glue> {
        self.glue.as_ref()
    }

    #[cfg(test)]
    pub(super) fn effects_mut(&mut self, id: BusId) -> &mut EffectChain {
        &mut self.list[self.places[id]].effects
    }
}

/// Gives the members of a glue their gain, which follows from their sum.
fn glue_together(glue: &mut Glue, buses: &mut [Bus], levels: &PerBus<Gain>) {
    let mut sum = StereoBlock::SILENCE;
    sum.silence(buses[0].out.left.len());
    for bus in buses.iter().filter(|bus| glue.holds(bus.id)) {
        sum.add(&bus.out, Gain::constant(1.0));
    }
    let gain = glue.gain(sum, levels);
    for bus in buses.iter_mut().filter(|bus| glue.holds(bus.id)) {
        bus.out.scale(gain);
    }
}
