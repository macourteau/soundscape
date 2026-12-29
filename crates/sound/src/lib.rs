//! Plays the music through a graph of audio nodes.
//!
//! A [`Performer`] lets a composition write its music ahead of the sound, and turns that into what
//! the audio engine [Tonemill](https://github.com/tonemill-dev/tonemill) understands: notes, chords,
//! a transport, values of parameters and edits of the graph. Every instrument that plays is a node.
//!
//! The graph has a bus for each element, with its level behind it, and one main mix. It has no sends
//! and no effects.

mod arrangement;
mod clock;
mod dial;
#[cfg(test)]
mod direct;
mod graph;
mod mixer;
mod own;
mod performer;

pub use performer::Performer;
