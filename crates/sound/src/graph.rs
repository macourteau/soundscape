//! The graph that plays the music.

use soundscape_engine::{echo::ShortEcho, element::Element, mixer::BusId};
use tonemill::{
    edit::Change,
    graph::{CvAction, Edge, EdgeId, End, Graph, NodeId, NodeSpec, Target},
    node::MakeNode,
    nodes::{
        self,
        additive::Additive,
        basic::{
            convert::Convert,
            mix::{self, Mix},
        },
        compressor::{self, Compressor},
        delay::{self, Delay},
        equalizer::{self, Equalizer},
        limiter::{self, Limiter},
        noise::Noise,
        reverb::Reverb,
        saturation::{self, Saturation},
        sink,
        tuned_noise::TunedNoise,
    },
    registry::Registry,
    unit::Ratio,
};

use crate::{
    bands,
    echoes::{self, Phrase},
    master, own, reverb,
    usual::{self, UsualLevelNode},
    yielding::{self, Yielding},
};

/// All buses lead here.
const MAIN: NodeId = NodeId::from_name("main");
/// What a listener hears.
pub(crate) const OUT: NodeId = NodeId::from_name("out");
/// The compressor that holds the main mix together.
const GLUE: NodeId = NodeId::from_name("glue");
/// The usual level of the main mix, which moves the threshold of the glue.
pub(crate) const USUAL: NodeId = NodeId::from_name("usual level");
/// The reverb behind the equalizer of its bus.
const REVERB: NodeId = NodeId::from_name("reverb");
const SATURATION: NodeId = NodeId::from_name("saturation");
const LIMITER: NodeId = NodeId::from_name("limiter");
/// The way from the glue to the saturation, whose gain makes room while many sliders are far up.
pub(crate) const ROOM: EdgeId = EdgeId::from_name("room");

/// The buses, each of which leads to the main mix. Those of the elements come first, in their order.
pub(crate) fn buses() -> impl Iterator<Item = BusId> {
    let elements = Element::ALL.map(BusId::Element).into_iter();
    elements.chain([
        BusId::Echo,
        BusId::PingPongEcho,
        BusId::LongEcho,
        BusId::Reverb,
    ])
}

/// What goes into a bus. For an element, these are its tracks.
pub(crate) fn bus(id: BusId) -> NodeId {
    NodeId::from_name(&format!("{id:?}"))
}

/// The equalizer behind a bus.
pub(crate) fn equalized(id: BusId) -> NodeId {
    NodeId::from_name(&format!("{id:?} equalized"))
}

/// The delay of a short echo behind its equalizer.
pub(crate) fn repeated(id: BusId) -> NodeId {
    NodeId::from_name(&format!("{id:?} repeated"))
}

/// The sound for which other elements make room.
const LEADING: NodeId = NodeId::from_name("leading");
/// What tells them how much.
const YIELDING: NodeId = NodeId::from_name("yielding");

/// A bus behind all that is done to it and its level.
fn leveled(id: BusId) -> NodeId {
    NodeId::from_name(&format!("{id:?} at its level"))
}

/// The edge whose gain is the level of a bus.
pub(crate) fn level(id: BusId) -> EdgeId {
    EdgeId::from_name(&format!("level of {id:?}"))
}

/// The short echo of a bus.
pub(crate) const fn short_echo(id: BusId) -> Option<ShortEcho> {
    match id {
        BusId::Echo => Some(ShortEcho::Steady),
        BusId::PingPongEcho => Some(ShortEcho::PingPong),
        _ => None,
    }
}

/// The node types that the graph uses.
pub(crate) fn types(own: impl MakeNode<f32>) -> Registry<f32> {
    types_with(own, Additive, TunedNoise, Noise)
}

/// The same with these for all instruments.
pub(crate) fn types_with(
    own: impl MakeNode<f32>,
    additive: impl MakeNode<f32>,
    tuned_noise: impl MakeNode<f32>,
    noise: impl MakeNode<f32>,
) -> Registry<f32> {
    let mut types = Registry::new();
    types
        .insert(own)
        .and_then(|()| types.insert(additive))
        .and_then(|()| types.insert(tuned_noise))
        .and_then(|()| types.insert(noise))
        .and_then(|()| types.insert(Mix))
        .and_then(|()| types.insert(Equalizer))
        .and_then(|()| types.insert(Delay::default()))
        .and_then(|()| types.insert(Convert))
        .and_then(|()| types.insert(UsualLevelNode))
        .and_then(|()| types.insert(Yielding))
        .and_then(|()| types.insert(Compressor))
        .and_then(|()| types.insert(Saturation))
        .and_then(|()| types.insert(Limiter))
        .and_then(|()| types.insert(Reverb))
        .expect("every type has a name of its own and describes its settings");
    types
}

/// The graph without instruments.
pub(crate) fn without_instruments() -> Graph {
    let mut graph = Graph::default();
    graph.nodes.insert(MAIN, NodeSpec::new(mix::NAME));
    graph.nodes.insert(LEADING, NodeSpec::new(mix::NAME));
    graph.nodes.insert(OUT, NodeSpec::new(sink::NAME));
    graph.nodes.extend([
        (GLUE, master::glue()),
        (USUAL, NodeSpec::new(usual::NAME)),
        (YIELDING, NodeSpec::new(yielding::NAME)),
        (SATURATION, master::saturation()),
        (LIMITER, master::limiter()),
    ]);
    let to_saturation = Edge::new((GLUE, compressor::OUT), (SATURATION, saturation::IN));
    let to_limiter = Edge::new((SATURATION, saturation::OUT), (LIMITER, limiter::IN));
    let threshold = Target::parameter(GLUE, compressor::THRESHOLD, CvAction::Moves);
    graph.edges.extend([
        (ROOM, to_saturation),
        (
            EdgeId::from_name("main to glue"),
            Edge::new((MAIN, mix::OUT), (GLUE, compressor::IN)),
        ),
        (
            EdgeId::from_name("main to usual level"),
            Edge::new((MAIN, mix::OUT), (USUAL, usual::MIX)),
        ),
        (
            EdgeId::from_name("usual level to glue"),
            Edge::new((USUAL, usual::OUT), threshold),
        ),
        (
            EdgeId::from_name("leading to yielding"),
            Edge::new((LEADING, mix::OUT), (YIELDING, yielding::IN)),
        ),
        (
            EdgeId::from_name("saturation to limiter"),
            to_limiter.with_gain(master::INTO_LIMITER),
        ),
        (
            EdgeId::from_name("limiter to out"),
            Edge::new((LIMITER, limiter::OUT), (OUT, sink::IN)),
        ),
    ]);
    let reverb_bus = bus(BusId::Reverb);
    for (id, number) in buses().zip(0..) {
        let [bus, equalized, leveled] = [bus(id), equalized(id), leveled(id)];
        graph.nodes.extend([
            (bus, NodeSpec::new(mix::NAME)),
            (equalized, bands::equalizer(id)),
            (leveled, NodeSpec::new(mix::NAME)),
        ]);
        let mut connect = |to: &str, edge| {
            let name = EdgeId::from_name(&format!("{id:?} to {to}"));
            graph.edges.insert(name, edge);
        };
        connect(
            "equalizer",
            Edge::new((bus, mix::OUT), (equalized, equalizer::IN)),
        );
        let place = mix::IN.at(number);
        connect("main", Edge::new((leveled, mix::OUT), (MAIN, place)));
        if matches!(id, BusId::Element(Element::Leads | Element::Bells)) {
            connect("leading", Edge::new((leveled, mix::OUT), (LEADING, place)));
        }
        if let Some(gain) = bands::room_for_leads(id) {
            let gain = Target::parameter(equalized, gain, CvAction::Moves);
            connect("yielding", Edge::new((YIELDING, yielding::OUT), gain));
        }
        let mut before_level = End::from((equalized, equalizer::OUT));
        if id == BusId::Reverb {
            connect(
                "reverb",
                Edge::new(before_level, (REVERB, nodes::reverb::IN)),
            );
            graph.nodes.insert(REVERB, reverb::node());
            before_level = (REVERB, nodes::reverb::OUT).into();
        }
        if matches!(id, BusId::Echo | BusId::PingPongEcho | BusId::LongEcho) {
            // An echo becomes part of the same room as everything else. The inputs that tracks take
            // are counted from 0, so these are free.
            let input = mix::IN.at(u32::MAX - number);
            let to_reverb = Edge::new((leveled, mix::OUT), (reverb_bus, input));
            connect("reverb", to_reverb.with_gain(reverb::FROM_ECHOES));
        }
        if let Some(echo) = short_echo(id) {
            connect("delay", Edge::new(before_level, (repeated(id), delay::IN)));
            graph.nodes.insert(repeated(id), echoes::short(echo));
            before_level = (repeated(id), delay::OUT).into();
        }
        connect(
            "usual level",
            Edge::new(before_level.clone(), (USUAL, usual::BUS.at(number))),
        );
        let to_level = Edge::new(before_level, (leveled, mix::IN));
        graph.edges.insert(level(id), to_level);
    }
    graph
}

/// A place in the graph where somebody can listen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tap {
    /// What a bus gives to the main mix.
    Bus(BusId),
    /// All of these together, before the glue.
    #[cfg(test)]
    Unglued,
    /// The same behind the glue.
    #[cfg(test)]
    Mix,
    /// What a listener hears, which is always there.
    #[cfg(test)]
    Out,
    /// The tracks of an element, before anything is done to them.
    #[cfg(test)]
    Tracks(Element),
}

impl Tap {
    /// The buses that lead to the main mix.
    pub(crate) fn stems() -> impl Iterator<Item = BusId> {
        buses()
    }

    /// The node that gives the sound to the application.
    pub(crate) fn sink(self) -> NodeId {
        #[cfg(test)]
        if self == Self::Out {
            return OUT;
        }
        NodeId::from_name(&format!("{self:?}"))
    }

    pub(crate) fn add_to(self, graph: &mut Graph) {
        let from: End = match self {
            Self::Bus(id) => (leveled(id), mix::OUT).into(),
            #[cfg(test)]
            Self::Unglued => (MAIN, mix::OUT).into(),
            #[cfg(test)]
            Self::Mix => (GLUE, compressor::OUT).into(),
            #[cfg(test)]
            Self::Out => return,
            #[cfg(test)]
            Self::Tracks(element) => (bus(BusId::Element(element)), mix::OUT).into(),
        };
        let edge = Edge::new(from, (self.sink(), sink::IN));
        graph.nodes.insert(self.sink(), NodeSpec::new(sink::NAME));
        graph
            .edges
            .insert(EdgeId::from_name(&format!("to {self:?}")), edge);
    }
}

/// Where a track is in the graph: the node of its instrument, and the edge from there to the
/// bus of its element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) node: NodeId,
    pub(crate) edge: EdgeId,
    element: Element,
    /// Its number among the tracks of the element.
    number: u32,
}

impl Place {
    /// That of a track of an element, counted from 0. The ids follow from that alone, so the same
    /// music has the same ones each time.
    pub(crate) fn of(element: Element, number: u32) -> Self {
        let name = format!("{element:?} {number}");
        Self {
            node: NodeId::from_name(&name),
            edge: EdgeId::from_name(&format!("{name} to its bus")),
            element,
            number,
        }
    }

    /// The edge to a shared effect. Its gain says how much the track sends there.
    pub(crate) fn send(self, to: BusId) -> EdgeId {
        let Self {
            element, number, ..
        } = self;
        EdgeId::from_name(&format!("{element:?} {number} to {to:?}"))
    }

    /// What adds a track with the node of its instrument. It sends this much to shared effects, and
    /// what goes to the long echo belongs to this phrase.
    pub(crate) fn added(
        self,
        node: NodeSpec,
        sends: impl IntoIterator<Item = (BusId, Ratio)>,
        phrase: Option<Phrase>,
    ) -> Vec<Change> {
        // No other track has this place, at any bus.
        let input = self.number * Element::ALL.len() as u32 + self.element as u32;
        let edge = |id, to, gain| Change::AddEdge {
            id,
            edge: Edge::new((self.node, own::OUT), (to, mix::IN.at(input))).with_gain(gain),
            group: None,
        };
        let to_bus = edge(self.edge, bus(BusId::Element(self.element)), Ratio(1.0));
        let sends = sends.into_iter().map(|(id, gain)| {
            let to = match (id, phrase) {
                (BusId::LongEcho, Some(phrase)) => phrase.input(),
                _ => bus(id),
            };
            edge(self.send(id), to, gain)
        });
        let node = Change::AddNode {
            id: self.node,
            node,
            group: None,
        };
        [node, to_bus].into_iter().chain(sends).collect()
    }

    /// What removes it, along with its edges.
    pub(crate) const fn removed(self) -> Change {
        Change::RemoveNode { id: self.node }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bus that is forgotten in one of these places changes so little that no other test would tell.
    #[test]
    fn every_bus_counts_for_the_usual_level_and_every_echo_is_in_the_room() {
        for (id, number) in buses().zip(0..) {
            let graph = without_instruments();
            let before_level = graph.edges[&level(id)].from.clone();
            let leads = |from: End, to: Target| {
                let mut edges = graph.edges.values();
                edges.any(|edge| edge.from == from && edge.to == to)
            };
            assert!(
                leads(before_level, (USUAL, usual::BUS.at(number)).into()),
                "{id:?} does not count for the usual level"
            );
            if matches!(id, BusId::Echo | BusId::PingPongEcho | BusId::LongEcho) {
                let to_room = (bus(BusId::Reverb), mix::IN.at(u32::MAX - number)).into();
                assert!(
                    leads((leveled(id), mix::OUT).into(), to_room),
                    "{id:?} is not in the room"
                );
            }
        }
    }
}
