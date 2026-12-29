//! Plays the music through a graph of audio nodes.
//!
//! A [`Performer`] lets a composition write its music ahead of the sound, and turns that into what
//! the audio engine [Tonemill](https://github.com/tonemill-dev/tonemill) understands: notes, chords,
//! a transport, values of parameters and edits of the graph. Every instrument that plays is a node.
//!
//! The graph leads all instruments to one mix. It has no levels, sends or effects.

mod arrangement;
mod clock;
#[cfg(test)]
mod direct;
mod graph;
mod own;
mod performer;

pub use performer::Performer;
