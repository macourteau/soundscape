//! The graph that plays the music.

use soundscape_engine::{element::Element, instruments::InstrumentId};
use tonemill::{
    edit::Change,
    graph::{Edge, EdgeId, Graph, NodeId, NodeSpec},
    node::MakeNode,
    nodes::{
        basic::mix::{self, Mix},
        sink,
    },
    registry::Registry,
};

use crate::own;

/// All instruments lead here.
const MAIN: NodeId = NodeId::from_name("main");
/// What a listener hears.
const OUT: NodeId = NodeId::from_name("out");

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
    graph.nodes.extend([
        (MAIN, NodeSpec::new(mix::NAME)),
        (OUT, NodeSpec::new(sink::NAME)),
    ]);
    let edge = Edge::new((MAIN, mix::OUT), (OUT, sink::IN));
    graph.edges.insert(EdgeId::from_name("main to out"), edge);
    graph
}

/// Where a track is in the graph: the node of its instrument, and the edge from there to the mix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) node: NodeId,
    pub(crate) edge: EdgeId,
    /// The number of its input at the mix, which no other track has.
    input: u32,
}

impl Place {
    /// That of a track of an element, counted from 0. The ids follow from that alone, so the same
    /// music has the same ones each time.
    pub(crate) fn of(element: Element, number: u32) -> Self {
        let name = format!("{element:?} {number}");
        Self {
            node: NodeId::from_name(&name),
            edge: EdgeId::from_name(&format!("{name} to main")),
            input: number * Element::ALL.len() as u32 + element as u32,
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
        let edge = Edge::new((self.node, own::OUT), (MAIN, mix::IN.at(self.input)));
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
