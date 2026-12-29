//! A node that knows how loud the music usually is, whatever the levels are.

#[cfg(test)]
mod tests;

use soundscape_engine::{
    audio::{Rate, SAMPLE_RATE},
    mixer::UsualLevel,
};
use tonemill::{
    Layout,
    node::{
        AudioInput, AudioInputs, Channels, CvOutput, MakeNode, Node, NodeDescription, NodeError,
        NodeType, Place, Session, Start, Stretch,
    },
    parameter::{Description, Descriptions, Key, Values},
    unit::{Decibels, Plain},
};

use crate::graph;

/// The name of the type.
pub(crate) const NAME: &str = "usual level";

/// What a bus plays, before its level. The number is its place among [all buses](graph::buses).
pub(crate) const BUS: Key<AudioInputs> = Key::new("bus");
/// All of them together, behind their levels.
pub(crate) const MIX: Key<AudioInput> = Key::new("mix");
/// How loud the mix usually is. As for a compressor, a sine at full scale has 0.
pub(crate) const OUT: Key<CvOutput<Decibels>> = Key::new("out");
/// The level of the bus with this number.
pub(crate) const LEVEL: Key<Plain> = Key::new("level");

/// What lies below this, in hertz, does not count, so that the bass does not conduct the rest.
pub(crate) const LOW_CUT: f32 = 100.0;

/// Seconds over which the usual level is a mean.
const MEMORY: f32 = 20.0;

/// How far the peak of a sine is above its mean square, in decibels.
const SINE: f64 = 3.01;

/// The node type. A compressor whose threshold follows it is equally gentle at every volume. With a
/// fixed one it would do nothing while the sliders are in the middle, and duck while they are high.
#[derive(Debug, Clone, Copy)]
pub(crate) struct UsualLevelNode;

impl NodeType for UsualLevelNode {
    type Settings = ();

    fn name(&self) -> &'static str {
        NAME
    }

    fn text(&self) -> &'static str {
        "Tells how loud a mix usually is at the levels that it has."
    }

    fn read(&self, _: &Values) -> Result<(), NodeError> {
        Ok(())
    }

    fn describe(&self, (): &(), _: &Session) -> Result<NodeDescription, NodeError> {
        let stereo = || Channels::Fixed(Layout::stereo());
        // Above 1, a level makes up for what the bus leaves to the bass.
        let levels = Plain(0.0)..=Plain(4.0);
        let level = Description::number(LEVEL, "The level of a bus.", levels, Plain(0.0))?;
        let count = graph::buses().count() as u32;
        Ok(NodeDescription::new()
            .with_listening_inputs(BUS, "A bus of the mix, before its level.", stereo())
            .with_listening_input(MIX, "All buses together, at their levels.", stereo())
            .with_cv_output(OUT, "How loud the mix usually is.")
            .with_parameters(Descriptions::parameters([level.repeated(count)])?))
    }
}

impl MakeNode<f32> for UsualLevelNode {
    fn make(&self, (): &(), start: &Start<'_>) -> Result<impl Node<f32>, NodeError> {
        let session = start.session();
        let samples = session.step().samples();
        let rate = Rate::new(session.rate().hz()).expect("the clock has one of these rates");
        let ticks = samples as f64 * f64::from(SAMPLE_RATE) / f64::from(rate.hertz());
        Ok(Running {
            buses: start.place(BUS)?,
            mix: start.place(MIX)?,
            out: start.place(OUT)?,
            levels: (0..)
                .zip(graph::buses())
                .map(|(number, _)| start.place(LEVEL.at(number)))
                .collect::<Result<_, _>>()?,
            silence: vec![0.0; samples].into(),
            sum: [(); 2].map(|()| vec![0.0; samples].into()),
            usual: usual_level(ticks, rate),
        })
    }
}

/// A usual level in a graph.
#[derive(Debug)]
struct Running {
    buses: Place<AudioInputs>,
    mix: Place<AudioInput>,
    out: Place<CvOutput<Decibels>>,
    /// Those of all buses.
    levels: Box<[Place<Plain>]>,
    /// What a bus without sound plays.
    silence: Box<[f32]>,
    /// The mix, which is used up.
    sum: [Box<[f32]>; 2],
    /// All that it remembers from one control step to the next.
    usual: UsualLevel,
}

/// One for all buses. `ticks` is the length of a control step.
fn usual_level(ticks: f64, rate: Rate) -> UsualLevel {
    UsualLevel::new(LOW_CUT, MEMORY, ticks, rate, |id| {
        graph::buses().any(|bus| bus == id)
    })
}

impl Node<f32> for Running {
    /// A node with an output for CV always gets whole control steps.
    fn compute(&mut self, stretch: &mut Stretch<'_, f32>) {
        for (number, id) in (0..).zip(graph::buses()) {
            let mut sounding = stretch.sounding(self.buses);
            let sound = sounding.find(|(other, _)| *other == number);
            let [left, right] = sound.map_or([&*self.silence; 2], |(_, sound)| {
                sound.channel_array().expect("the input is stereo")
            });
            self.usual.measure(id, left, right);
        }
        let mix = stretch.input(self.mix);
        let sides: [_; 2] = mix.channel_array().expect("the input is stereo");
        for (sum, side) in self.sum.iter_mut().zip(sides) {
            sum.copy_from_slice(side);
        }
        let level = |id| {
            let number = graph::buses().position(|bus| bus == id);
            let place = self.levels[number.expect("only these are measured")];
            stretch.parameter(place).now.0 as f32
        };
        let sum = self.sum.each_mut().map(|side| &mut **side);
        let usual = self.usual.follow(sum, level).power;
        // Silence has a level too, far below every threshold.
        let decibels = 10.0 * (f64::from(usual) + 1e-12).log10() + SINE;
        stretch.set_cv(self.out, Decibels(decibels));
    }
}
