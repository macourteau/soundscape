//! Soundscape's own instruments as nodes.

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use soundscape_engine::{
    Music, Transport,
    audio::StereoMut,
    chance::Chance,
    echo::ShortEcho,
    element::Element,
    event::{Note, NoteId, Velocity},
    harmony::{Chord, Pitch, PitchClass},
    instruments::{InstrumentId, LiveInstrument, Turn},
    time::Tempo,
};
use tonemill::{
    Amount, Layout, NoteAction, Position,
    node::{
        Activity, AudioOutput, Channels, Controls, MakeNode, Node, NodeDescription, NodeError,
        NodeType, NoteInput, Place, Session, Start, Stretch,
    },
    parameter::{Description, Descriptions, Key, Values},
    unit::Ratio,
};

use crate::clock::Clock;

/// The name of the type.
pub(crate) const NAME: &str = "own instrument";

/// Which instrument it is, as its place in [`InstrumentId::ALL`]. It can turn into those that it
/// resembles.
pub(crate) const INSTRUMENT: Key<u32> = Key::new("instrument");

/// Notes and chords. A note that ends with [`GIVES_WAY`] is replaced by one on another node.
pub(crate) const NOTES: Key<NoteInput> = Key::new("notes");
/// The sound.
pub(crate) const OUT: Key<AudioOutput> = Key::new("out");

/// The instrument that turns into another one.
pub(crate) const FROM: Key<u32> = Key::new("from");
/// The instrument that it becomes.
pub(crate) const INTO: Key<u32> = Key::new("into");
/// How much of the time has passed that it takes to become that.
pub(crate) const PROGRESS: Key<Ratio> = Key::new("progress");
/// The listener's brightness.
pub(crate) const BRIGHTNESS: Key<Ratio> = Key::new("brightness");
/// Whether the short echo in use is the ping-pong one. Notes are tuned to their repeats.
pub(crate) const PING_PONG: Key<bool> = Key::new("ping-pong");

/// How fast a note is released that gives way to one on another node.
pub(crate) const GIVES_WAY: Amount = Amount::ONE;

/// The node type. Its nodes share the music's chance and the moment at which their clock begins.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OwnInstrument {
    pub(crate) clock: Clock,
    pub(crate) chance: Chance,
}

/// The number by which settings and parameters name an instrument.
pub(crate) fn number_of(id: InstrumentId) -> u32 {
    let place = InstrumentId::ALL.iter().position(|&other| other == id);
    place.expect("the list has every instrument") as u32
}

impl NodeType for OwnInstrument {
    type Settings = InstrumentId;

    fn name(&self) -> &'static str {
        NAME
    }

    fn text(&self) -> &'static str {
        "Plays one of Soundscape's own instruments."
    }

    fn settings(&self) -> Result<Descriptions, NodeError> {
        let text = "Which instrument it is.";
        Ok(Descriptions::settings([instrument(INSTRUMENT, text, 0)?])?)
    }

    fn read(&self, settings: &Values) -> Result<InstrumentId, NodeError> {
        let id = InstrumentId::ALL[settings.get(INSTRUMENT)? as usize];
        if id.build().is_none() {
            return Err(NodeError::refused(
                INSTRUMENT,
                format!("another node plays {id:?}"),
            ));
        }
        Ok(id)
    }

    fn describe(&self, id: &InstrumentId, _: &Session) -> Result<NodeDescription, NodeError> {
        let id = number_of(*id);
        let share = |key, text, default| {
            Description::number(key, text, Ratio(0.0)..=Ratio(1.0), Ratio(default))
        };
        let parameters = [
            instrument(FROM, "The instrument that turns into another one.", id)?,
            instrument(INTO, "The instrument that it becomes.", id)?,
            share(PROGRESS, "How far it has become that.", 1.0)?,
            share(BRIGHTNESS, "How bright it sounds.", 0.5)?,
            Description::switch(
                PING_PONG,
                "Whether its notes suit the ping-pong echo.",
                false,
            ),
        ];
        Ok(NodeDescription::new()
            .with_note_input(NOTES, "The notes to play, and the chords.")
            .with_audio_output(OUT, "The sound.", Channels::Fixed(Layout::stereo()))
            .with_parameters(Descriptions::parameters(parameters)?))
    }
}

/// A description of something that names an instrument.
fn instrument(key: Key<u32>, text: &'static str, id: u32) -> Result<Description, NodeError> {
    let last = InstrumentId::ALL.len() as u32 - 1;
    Ok(Description::whole(key, text, 0..=last, id)?)
}

impl MakeNode<f32> for OwnInstrument {
    fn make(&self, id: &InstrumentId, start: &Start<'_>) -> Result<impl Node<f32>, NodeError> {
        Ok(Running {
            clock: self.clock,
            output: start.place(OUT)?,
            from: start.place(FROM)?,
            into: start.place(INTO)?,
            progress: start.place(PROGRESS)?,
            brightness: start.place(BRIGHTNESS)?,
            ping_pong: start.place(PING_PONG)?,
            turn: Turn::none(*id),
            bright: 0.5,
            state: State::new(*id, self),
        })
    }
}

/// An own instrument in a graph.
#[derive(Debug)]
struct Running {
    clock: Clock,
    output: Place<AudioOutput>,
    from: Place<u32>,
    into: Place<u32>,
    progress: Place<Ratio>,
    brightness: Place<Ratio>,
    ping_pong: Place<bool>,
    /// What the parameters say in this control step.
    turn: Turn,
    bright: f32,
    state: State,
}

/// All that it remembers from one control step to the next.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct State {
    element: Element,
    instrument: LiveInstrument,
    /// The key stays as it was at the start. No instrument asks for it.
    music: Music,
    /// The last note that others gave way to.
    last: Option<Pitch>,
}

impl Node<f32> for Running {
    fn begin_step(&mut self, controls: &Controls<'_, f32>) {
        let [from, into] = [self.from, self.into]
            .map(|place| InstrumentId::ALL[controls.parameter(place).now as usize]);
        self.turn = Turn {
            from,
            into,
            progress: controls.parameter(self.progress).now.0 as f32,
        };
        self.bright = controls.parameter(self.brightness).now.0 as f32;
        self.state.music.short_echo = if controls.parameter(self.ping_pong).now {
            ShortEcho::PingPong
        } else {
            ShortEcho::Steady
        };
    }

    /// The sound depends a little on where it is cut, because levels go in a straight line from one
    /// cut to the next. Blocks of the music are the longest parts, as a control step is far longer
    /// than one at a low rate.
    fn compute(&mut self, stretch: &mut Stretch<'_, f32>) {
        let mut pieces = stretch.pieces();
        while let Some(mut piece) = pieces.next_piece() {
            let (first, frames) = (piece.sample(), piece.frames());
            let last = first + frames as u64;
            let (time, transport) = (piece.time(), piece.transport());
            let now = Transport::new(
                self.clock.tick(first),
                units(transport.position(time)),
                Tempo::try_from(transport.tempo(time).milli_bpm())
                    .expect("the performer sends tempos of the music"),
            );
            let state = &mut self.state;
            state.go_to(now, self.turn);
            for event in piece.notes() {
                state.hear(&event.action, self.bright, self.clock);
            }

            let mut out = piece.output(self.output);
            out.silence();
            let [left, right] = out.channel_array_mut().expect("the output is stereo");
            let mut start = first;
            while start < last {
                let end = self.clock.next_block(start).min(last);
                let part = (start - first) as usize..(end - first) as usize;
                let from = self.clock.tick(start);
                if start > first {
                    state.go_to(now.at(from), self.turn);
                }
                let out = StereoMut {
                    left: &mut left[part.clone()],
                    right: &mut right[part],
                    // Two samples can share a tick at a rate above that of the clock.
                    ticks: ((self.clock.tick(end) - from) as usize).max(1),
                };
                state.instrument.render(self.bright, &state.music, out);
                start = end;
            }
        }
    }

    fn end_step(&mut self) -> Activity {
        if self.state.instrument.is_silent() {
            Activity::Resting
        } else {
            Activity::Sounding
        }
    }
}

impl State {
    fn new(id: InstrumentId, shared: &OwnInstrument) -> Self {
        Self {
            element: id.definition().element,
            instrument: LiveInstrument::new(id).expect("settings name no others"),
            music: Music {
                rate: shared.clock.rate(),
                chance: shared.chance,
                ..Music::default()
            },
            last: None,
        }
    }

    /// Brings the music and the settings of the instrument to a moment.
    fn go_to(&mut self, now: Transport, turn: Turn) {
        self.music.transport = now;
        self.instrument
            .tune(self.music.chance, now.time(), |_| turn);
    }

    fn hear(&mut self, action: &NoteAction, brightness: f32, clock: Clock) {
        match *action {
            NoteAction::Start {
                id,
                pitch,
                velocity,
            } => {
                let note = Note {
                    id: NoteId(id.0 as u32),
                    element: self.element,
                    pitch: Pitch(pitch.semitones() as u8),
                    velocity: Velocity((velocity.get() * 127.0).round() as u8),
                };
                let is_one_player = self.element.is_one_player();
                if is_one_player {
                    self.give_way(note.pitch);
                }
                self.instrument.note_on(note, brightness, &self.music);
                if is_one_player {
                    self.instrument.accent();
                }
            }
            NoteAction::End { id, velocity } => {
                if velocity == GIVES_WAY {
                    // Nobody here knows how softly the other note starts. This is as if it did so here.
                    let seconds = self.instrument.room_for_note(false);
                    self.instrument.give_way(seconds);
                }
                self.instrument.note_off(NoteId(id.0 as u32));
            }
            NoteAction::Chord { present, next } => {
                let harmony = &mut self.music.harmony;
                harmony.chord = chord(&present);
                if let Some((next, begins)) = next {
                    (harmony.next, harmony.chord_ends) = (chord(&next), clock.moment(begins));
                }
            }
            // The performer sends nothing else.
            _ => {}
        }
    }

    /// Lets what sounds give way to a note at this pitch.
    fn give_way(&mut self, pitch: Pitch) {
        let is_repeated = self.last.replace(pitch) == Some(pitch);
        let seconds = self.instrument.room_for_note(is_repeated);
        self.instrument.give_way(seconds);
    }
}

/// A position in the units of the engine.
fn units(position: Position) -> u64 {
    (position.as_quarter_notes_f64() * Transport::BEAT as f64).round() as u64
}

/// A chord in the terms of the engine. It allocates nothing.
fn chord(chord: &tonemill::Chord) -> Chord {
    let class = |class: tonemill::PitchClass| {
        PitchClass::try_from(class.semitones() as u8).expect("it is below 12")
    };
    Chord {
        root: class(chord.root()),
        tones: chord.pitches().iter().copied().map(class).collect(),
    }
}
