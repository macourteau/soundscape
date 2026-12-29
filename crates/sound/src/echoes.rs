//! The delays behind the shared echoes.

#[cfg(test)]
mod tests;

use soundscape_engine::{
    chance::Chance,
    echo::{Repeats, ShortEcho},
    mixer::BusId,
    time::{SampleTime, Tempo},
};
use tonemill::{
    Layout,
    edit::Change,
    graph::{Edge, EdgeId, NodeId, NodeSpec},
    nodes::{
        basic::{convert, mix},
        delay::{
            self, FADE_TIME, FEEDBACK, FEEDBACK_HIGH_CUT, LEVEL, LONGEST, PING_PONG, TAPS, TIME,
        },
    },
    unit::{Decibels, Hertz, Plain, Ratio, Seconds, Time},
};

use crate::{
    arrangement::{Message, Parameter},
    clock::SECOND,
    graph,
};

/// A high cut and its Q.
pub(crate) type HighCut = (Hertz, Plain);

/// What a repeat of the short echoes loses, and each later one again.
pub(crate) const SHORT_CUT: HighCut = (Hertz(1_900.0), Plain(0.707));

/// What the long echo loses, which is as dark as the first repeat of the others.
pub(crate) const LONG_CUT: HighCut = (Hertz(2_000.0), Plain(0.6));

/// Share of each short repeat that feeds the next.
const FED_BACK: Ratio = Ratio(0.45);

/// How far the repeats of the ping-pong echo go to the sides. Much more tires on headphones.
const WIDTH: Ratio = Ratio(0.3);

/// Level of the first repeat of a phrase, the second and so on.
const LEVELS: [f64; Repeats::MOST] = [1.0, 0.5, 0.25];

/// Ticks from one drawn level of the long echo to the next. In a lively scene, a phrase comes back
/// every two or three minutes. So the level mostly moves by a little from one to the next.
const LEVEL_MOVES: u64 = 300 * SECOND;

/// Decibels by which the faintest phrase is below the loudest one.
const FAINTEST: f32 = 5.0;

/// How loud a phrase comes back, beside the loudest one. All of its repeats share this, so that it
/// never swells while it is heard.
pub(crate) fn level(chance: Chance, opened: SampleTime) -> f32 {
    let loud = chance.wander_along(0, "long echo level", LEVEL_MOVES, opened);
    10.0_f32.powf(FAINTEST * (loud - 1.0) / 20.0)
}

/// Seconds by which a high cut makes tones late that lie well below it. The time of a delay is
/// shorter by as much. A tone that makes whole cycles from one repeat to the next then meets all of
/// them in step.
fn late((Hertz(frequency), Plain(q)): HighCut) -> f64 {
    1.0 / (std::f64::consts::TAU * frequency * q)
}

/// Seconds in which a short echo goes over to another time, by a fade. A gliding tempo causes one
/// fade after another, and shorter ones make a held note flutter.
const FADE: u32 = 1;

/// The delay of a short echo, all but its [`Interval`].
pub(crate) fn short(echo: ShortEcho) -> NodeSpec {
    // One beat.
    let longest = Tempo::MIN.samples_per_beat() / SECOND as f64;
    let node = NodeSpec::new(delay::NAME)
        .with_setting(LONGEST, Seconds(longest))
        .with_value(FADE_TIME, Seconds(FADE.into()))
        .with_value(FEEDBACK, FED_BACK)
        .with_value(FEEDBACK_HIGH_CUT, SHORT_CUT.0);
    match echo {
        ShortEcho::Steady => node,
        ShortEcho::PingPong => node
            .with_value(PING_PONG, true)
            .with_value(delay::PING_PONG_WIDTH, WIDTH),
    }
}

/// The time from one repeat of a short echo to the next.
///
/// It is told in seconds and at most once in the time of a fade, although the tempo glides all the
/// time. In beats the delay would follow the tempo closely, and bend the pitch of its repeats by up to
/// a semitone.
#[derive(Debug)]
pub(crate) struct Interval {
    /// The bus of the echo.
    bus: BusId,
    echo: ShortEcho,
    /// When the core was told last, and of how many seconds.
    told: Option<(SampleTime, f64)>,
}

impl Interval {
    pub(crate) const fn new(bus: BusId, echo: ShortEcho) -> Self {
        Self {
            bus,
            echo,
            told: None,
        }
    }

    /// What to tell the core at a moment with this tempo.
    pub(crate) fn follow(&mut self, now: SampleTime, tempo: Tempo) -> Option<Message> {
        let ticks = self.echo.interval().beats() * tempo.samples_per_beat();
        let seconds = ticks / SECOND as f64 - late(SHORT_CUT);
        if self.told.is_some_and(|(then, told)| {
            told.to_bits() == seconds.to_bits() || now < then + u64::from(FADE) * SECOND
        }) {
            return None;
        }
        self.told = Some((now, seconds));
        let node = graph::repeated(self.bus);
        let time = Parameter::new(node, TIME);
        Some(Message::Value(time, Time::Seconds(seconds).into()))
    }
}

/// A phrase that the long echo repeats, with a delay of its own. So nothing is left of the phrase
/// before, and no memory is held while nothing is repeated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Phrase {
    number: u32,
    /// What the tracks give to it.
    sum: NodeId,
    /// The same in mono, because the memory is long.
    mono: NodeId,
    repeats: NodeId,
    /// The edge from its repeats to the others of the long echo.
    pub(crate) edge: EdgeId,
}

impl Phrase {
    /// That with this number. The ids follow from it alone.
    pub(crate) fn of(number: u32) -> Self {
        let node = |what: &str| NodeId::from_name(&format!("phrase {number} {what}"));
        Self {
            number,
            sum: node("together"),
            mono: node("in mono"),
            repeats: node("repeated"),
            edge: EdgeId::from_name(&format!("phrase {number} to the long echo")),
        }
    }

    /// What adds it, at this [`level`].
    pub(crate) fn added(self, Repeats { delay, count }: Repeats, level: f32) -> Vec<Change> {
        let late = late(LONG_CUT);
        let time = |number: u32| {
            let ticks = u64::from(number) * u64::from(delay);
            ticks as f64 / SECOND as f64 - late
        };
        let count = count.into();
        let repeats = NodeSpec::new(delay::NAME)
            .with_setting(TAPS, count)
            .with_setting(LONGEST, Seconds(time(count)))
            .with_value(FEEDBACK, Ratio(0.0));
        let repeats = (0..count).zip(LEVELS).fold(repeats, |node, (tap, level)| {
            node.with_value(TIME.at(tap), Time::Seconds(time(tap + 1)))
                .with_value(LEVEL.at(tap), Decibels(20.0 * level.log10()))
        });
        let node = |id, node| Change::AddNode {
            id,
            node,
            group: None,
        };
        let edge = |id, edge| Change::AddEdge {
            id,
            edge,
            group: None,
        };
        let mono = NodeSpec::new(convert::NAME).with_setting(convert::LAYOUT, Layout::mono());
        let id = |to: &str| EdgeId::from_name(&format!("phrase {} {to}", self.number));
        vec![
            node(self.sum, NodeSpec::new(mix::NAME)),
            node(self.mono, mono),
            node(self.repeats, repeats),
            edge(
                id("into mono"),
                Edge::new((self.sum, mix::OUT), (self.mono, convert::IN)),
            ),
            edge(
                id("into its delay"),
                Edge::new((self.mono, convert::OUT), (self.repeats, delay::IN))
                    .with_gain(Ratio(level.into())),
            ),
            edge(
                self.edge,
                Edge::new(
                    (self.repeats, delay::OUT),
                    (graph::bus(BusId::LongEcho), mix::IN.at(self.number)),
                ),
            ),
        ]
    }

    /// What removes it, along with all edges.
    pub(crate) fn removed(self) -> [Change; 3] {
        [self.sum, self.mono, self.repeats].map(|id| Change::RemoveNode { id })
    }

    /// The node to which tracks send.
    pub(crate) const fn input(self) -> NodeId {
        self.sum
    }
}
