//! The graph that plays the music.

use soundscape_engine::{element::Element, instruments::InstrumentId, mixer::BusId};
use tonemill::{
    edit::Change,
    graph::{Edge, EdgeId, End, Graph, NodeId, NodeSpec},
    node::MakeNode,
    nodes::{
        basic::mix::{self, Mix},
        sink,
    },
    registry::Registry,
};

use crate::own;

/// All buses lead here.
const MAIN: NodeId = NodeId::from_name("main");
/// What a listener hears.
pub(crate) const OUT: NodeId = NodeId::from_name("out");
/// The way to the master, whose gain makes room while many sliders are far up.
pub(crate) const ROOM: EdgeId = EdgeId::from_name("room");

/// All tracks of an element lead here.
fn bus(element: Element) -> NodeId {
    NodeId::from_name(&format!("{element:?}"))
}

/// The bus of an element behind its level.
fn leveled(element: Element) -> NodeId {
    NodeId::from_name(&format!("{element:?} at its level"))
}

/// The edge whose gain is the level of an element.
pub(crate) fn level(element: Element) -> EdgeId {
    EdgeId::from_name(&format!("level of {element:?}"))
}

/// The node types that the graph uses.
pub(crate) fn types(own: impl MakeNode<f32>) -> Registry<f32> {
    let mut types = Registry::new();
    types
        .insert(own)
        .and_then(|()| types.insert(Mix))
        .expect("every type has a name of its own and describes its settings");
    types
}

/// The graph without instruments.
pub(crate) fn without_instruments() -> Graph {
    let mut graph = Graph::default();
    graph.nodes.insert(MAIN, NodeSpec::new(mix::NAME));
    graph.nodes.insert(OUT, NodeSpec::new(sink::NAME));
    let to_out = Edge::new((MAIN, mix::OUT), (OUT, sink::IN));
    graph.edges.insert(ROOM, to_out);
    for element in Element::ALL {
        let [bus, leveled] = [bus(element), leveled(element)];
        for node in [bus, leveled] {
            graph.nodes.insert(node, NodeSpec::new(mix::NAME));
        }
        let to_level = Edge::new((bus, mix::OUT), (leveled, mix::IN));
        let to_main = Edge::new((leveled, mix::OUT), (MAIN, mix::IN.at(element as u32)));
        let id = EdgeId::from_name(&format!("{element:?} to main"));
        graph
            .edges
            .extend([(level(element), to_level), (id, to_main)]);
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
        Element::ALL.into_iter().map(BusId::Element)
    }

    /// The node that gives the sound to the application.
    pub(crate) fn sink(self) -> NodeId {
        NodeId::from_name(&format!("{self:?}"))
    }

    pub(crate) fn add_to(self, graph: &mut Graph) {
        let from = match self {
            Self::Stem(BusId::Element(element)) => leveled(element),
            Self::Stem(id) => unreachable!("no bus {id:?} leads to the main mix"),
            Self::Mix => MAIN,
            #[cfg(test)]
            Self::Tracks(element) => bus(element),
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
    bus: NodeId,
    /// The number of its input at the bus, which no other track has.
    input: u32,
}

impl Place {
    /// That of a track of an element, counted from 0. The ids follow from that alone, so the same
    /// music has the same ones each time.
    pub(crate) fn of(element: Element, number: u32) -> Self {
        let name = format!("{element:?} {number}");
        Self {
            node: NodeId::from_name(&name),
            edge: EdgeId::from_name(&format!("{name} to its bus")),
            bus: bus(element),
            input: number,
        }
    }

    /// What adds a track with an instrument, as it is with these values of its parameters.
    pub(crate) fn added(
        self,
        instrument: InstrumentId,
        with_values: impl FnOnce(NodeSpec) -> NodeSpec,
    ) -> [Change; 2] {
        let node =
            NodeSpec::new(own::NAME).with_setting(own::INSTRUMENT, own::number_of(instrument));
        let edge = Edge::new((self.node, own::OUT), (self.bus, mix::IN.at(self.input)));
        [
            Change::AddNode {
                id: self.node,
                node: with_values(node),
                group: None,
            },
            Change::AddEdge {
                id: self.edge,
                edge,
                group: None,
            },
        ]
    }

    /// What removes it, along with the edge.
    pub(crate) const fn removed(self) -> Change {
        Change::RemoveNode { id: self.node }
    }
}
