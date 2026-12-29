//! A node that tells how far other sounds make room for the leads and the bells.

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use soundscape_engine::{
    audio::{BLOCK, Rate, SAMPLE_RATE},
    effects::Ear,
    mixer::ROOM_FOR_LEADS,
};
use tonemill::{
    Layout,
    node::{
        Activity, AudioInput, Channels, CvOutput, MakeNode, Node, NodeDescription, NodeError,
        NodeType, Place, Session, Start, Stretch,
    },
    parameter::{Key, Values},
    unit::Decibels,
};

/// The name of the type.
pub(crate) const NAME: &str = "yielding";

/// What gets room.
pub(crate) const IN: Key<AudioInput> = Key::new("in");
/// The gain of a band that yields.
pub(crate) const OUT: Key<CvOutput<Decibels>> = Key::new("out");

/// The output moves in steps of so many decibels, which nobody hears. A band is much cheaper while
/// it stands still.
const STEP: f32 = 0.04;

/// The node type. It filters the sound once for all bands that yield. The equalizer could do so as
/// well, but there each band listens for itself.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Yielding;

impl NodeType for Yielding {
    type Settings = ();

    fn name(&self) -> &'static str {
        NAME
    }

    fn text(&self) -> &'static str {
        "Tells how far other sounds make room for this one."
    }

    fn read(&self, _: &Values) -> Result<(), NodeError> {
        Ok(())
    }

    fn describe(&self, (): &(), _: &Session) -> Result<NodeDescription, NodeError> {
        let stereo = Channels::Fixed(Layout::stereo());
        Ok(NodeDescription::new()
            .with_listening_input(IN, "The sound that gets room.", stereo)
            .with_cv_output(OUT, "The gain of the others."))
    }
}

impl MakeNode<f32> for Yielding {
    fn make(&self, (): &(), start: &Start<'_>) -> Result<impl Node<f32>, NodeError> {
        let rate =
            Rate::new(start.session().rate().hz()).expect("the clock has one of these rates");
        Ok(Running {
            input: start.place(IN)?,
            output: start.place(OUT)?,
            ear: SteadyEar::new(rate),
            told: 0.0,
        })
    }
}

/// An ear that hears stretches as long as a block whatever the control step is, so that it hears the
/// same at every sample rate.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct SteadyEar {
    ear: Ear,
    /// The block that it hears next, on both sides, and how much of it has come.
    block: [Box<[f32]>; 2],
    filled: usize,
    /// The decibels to yield.
    yielded: f32,
}

impl SteadyEar {
    fn new(rate: Rate) -> Self {
        let yielding = ROOM_FOR_LEADS.yields.expect("the band yields");
        let samples = BLOCK as f64 * f64::from(rate.hertz()) / f64::from(SAMPLE_RATE);
        let block = vec![0.0; samples.round() as usize];
        Self {
            ear: Ear::new(yielding, &ROOM_FOR_LEADS, rate),
            block: [(); 2].map(|()| block.clone().into()),
            filled: 0,
            yielded: 0.0,
        }
    }

    /// Hears what comes next on both sides, which have the same length.
    fn follow(&mut self, mut sides: [&[f32]; 2]) {
        while !sides[0].is_empty() {
            let count = (self.block[0].len() - self.filled).min(sides[0].len());
            for (block, side) in self.block.iter_mut().zip(&mut sides) {
                let (heard, rest) = side.split_at(count);
                block[self.filled..][..count].copy_from_slice(heard);
                *side = rest;
            }
            self.filled += count;
            let [left, right] = &self.block;
            if self.filled == left.len() {
                self.yielded = self.ear.follow(left, right);
                self.filled = 0;
            }
        }
    }
}

/// The node in a graph.
#[derive(Debug)]
struct Running {
    input: Place<AudioInput>,
    output: Place<CvOutput<Decibels>>,
    /// All that it remembers from one control step to the next, but for what it told.
    ear: SteadyEar,
    /// What the output said last.
    told: f32,
}

impl Node<f32> for Running {
    /// A node with an output for CV always gets whole control steps.
    fn compute(&mut self, stretch: &mut Stretch<'_, f32>) {
        let sound = stretch.input(self.input);
        let sides = sound.channel_array().expect("the input is stereo");
        self.ear.follow(sides);
        let yielded = self.ear.yielded;
        if self.ear.ear.rests() {
            self.told = 0.0;
        } else if (yielded - self.told).abs() >= STEP {
            self.told = yielded;
        }
        stretch.set_cv(self.output, Decibels(f64::from(0.0 - self.told)));
    }

    fn end_step(&mut self) -> Activity {
        if self.ear.ear.rests() {
            Activity::Resting
        } else {
            Activity::Sounding
        }
    }
}
