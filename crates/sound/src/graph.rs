//! The graph that plays the music.

use soundscape_engine::{
    echo::ShortEcho, element::Element, instruments::InstrumentId, mixer::BusId,
};
use tonemill::{
    edit::Change,
    graph::{Edge, EdgeId, End, Graph, NodeId, NodeSpec},
    node::MakeNode,
    nodes::{
        basic::{
            convert::Convert,
            mix::{self, Mix},
        },
        delay::{self, Delay},
        equalizer::{self, Equalizer},
        sink,
    },
    registry::Registry,
    unit::Ratio,
};

use crate::{
    bands,
    echoes::{self, Phrase},
    own,
};

/// All buses lead here.
const MAIN: NodeId = NodeId::from_name("main");
/// What a listener hears.
pub(crate) const OUT: NodeId = NodeId::from_name("out");
/// The way to the master, whose gain makes room while many sliders are far up.
pub(crate) const ROOM: EdgeId = EdgeId::from_name("room");

/// The buses, each of which leads to the main mix. Those of the elements come first, in their order.
pub(crate) fn buses() -> impl Iterator<Item = BusId> {
    let echoes = [BusId::Echo, BusId::PingPongEcho, BusId::LongEcho];
    Element::ALL.map(BusId::Element).into_iter().chain(echoes)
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
    let mut types = Registry::new();
    types
        .insert(own)
        .and_then(|()| types.insert(Mix))
        .and_then(|()| types.insert(Equalizer))
        .and_then(|()| types.insert(Delay))
        .and_then(|()| types.insert(Convert))
        .expect("every type has a name of its own and describes its settings");
    types
}

/// The graph without instruments.
pub(crate) fn without_instruments() -> Graph {
    let mut graph = Graph::default();
    graph.nodes.insert(MAIN, NodeSpec::new(mix::NAME));
    graph.nodes.insert(LEADING, NodeSpec::new(mix::NAME));
    graph.nodes.insert(OUT, NodeSpec::new(sink::NAME));
    let to_out = Edge::new((MAIN, mix::OUT), (OUT, sink::IN));
    graph.edges.insert(ROOM, to_out);
    for (id, place) in buses().zip(0..) {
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
        let place = mix::IN.at(place);
        connect("main", Edge::new((leveled, mix::OUT), (MAIN, place)));
        if matches!(id, BusId::Element(Element::Leads | Element::Bells)) {
            connect("leading", Edge::new((leveled, mix::OUT), (LEADING, place)));
        }
        if bands::makes_room(id) {
            let to = (equalized, equalizer::SIDECHAIN);
            connect("sidechain", Edge::new((LEADING, mix::OUT), to));
        }
        let mut before_level = End::from((equalized, equalizer::OUT));
        if let Some(echo) = short_echo(id) {
            connect("delay", Edge::new(before_level, (repeated(id), delay::IN)));
            graph.nodes.insert(repeated(id), echoes::short(echo));
            before_level = (repeated(id), delay::OUT).into();
        }
        let to_level = Edge::new(before_level, (leveled, mix::IN));
        graph.edges.insert(level(id), to_level);
    }
    graph
}

/// A place in the graph where somebody can listen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tap {
    /// What a bus gives to the main mix.
    Stem(BusId),
    /// All of these together.
    Mix,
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
        NodeId::from_name(&format!("{self:?}"))
    }

    pub(crate) fn add_to(self, graph: &mut Graph) {
        let from = match self {
            Self::Stem(id) => leveled(id),
            Self::Mix => MAIN,
            #[cfg(test)]
            Self::Tracks(element) => bus(BusId::Element(element)),
        };
        let edge = Edge::new(End::from((from, mix::OUT)), (self.sink(), sink::IN));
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

    /// What adds a track with an instrument, as it is with these values of its parameters. It
    /// sends this much to shared effects, and what goes to the long echo belongs to this phrase.
    pub(crate) fn added(
        self,
        instrument: InstrumentId,
        with_values: impl FnOnce(NodeSpec) -> NodeSpec,
        sends: impl IntoIterator<Item = (BusId, Ratio)>,
        phrase: Option<Phrase>,
    ) -> Vec<Change> {
        let node =
            NodeSpec::new(own::NAME).with_setting(own::INSTRUMENT, own::number_of(instrument));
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
            node: with_values(node),
            group: None,
        };
        [node, to_bus].into_iter().chain(sends).collect()
    }

    /// What removes it, along with its edges.
    pub(crate) const fn removed(self) -> Change {
        Change::RemoveNode { id: self.node }
    }
}
