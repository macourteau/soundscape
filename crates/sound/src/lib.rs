//! Plays the music through a graph of audio nodes.
//!
//! A [`Performer`] lets a composition write its music ahead of the sound, and turns that into what
//! the audio engine [Tonemill](https://github.com/tonemill-dev/tonemill) understands: notes, chords,
//! a transport, values of parameters and edits of the graph. Every instrument that plays is a node.
//!
//! The graph has a bus for each element, each shared echo and the reverb, with an equalizer and its
//! level behind it. Every instrument sends to the echoes and the reverb as well. All buses lead to one
//! main mix, which goes through a compressor, a saturation and a limiter.

mod arrangement;
mod bands;
mod clock;
mod dial;
#[cfg(test)]
mod direct;
mod echoes;
#[cfg(test)]
mod faults;
mod graph;
mod held;
mod master;
mod mixer;
mod own;
mod performer;
mod player;
mod quality;
mod reverb;
mod sends;
#[cfg(test)]
mod stage;
mod usual;
mod yielding;

pub use performer::Performer;
pub use quality::Quality;
