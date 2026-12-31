//! What a listener hears of the held instruments.
//!
//! Run with `--nocapture` to see the figures.

mod basses;
mod morphs;
mod noises;
mod tones;

use soundscape_engine::{
    Music, Transport,
    audio::{BLOCK, Rate, SAMPLE_RATE, StereoBlock},
    chance::Chance,
    element::Element,
    event::{Note, NoteId, Velocity},
    harmony::{HarmonicPlan, Pitch},
    instruments::{InstrumentId, Profile},
    test_sound::{Recording, spectrum},
    time::{SampleTime, Tempo},
};
use tonemill::{
    Amount, Audio, ControlStep,
    audio::{AudioIo, AudioSide},
    control::{ControlSide, Core},
    graph::{Edge, EdgeId, Graph, NodeId, NodeSpec},
    node::Session,
    nodes::sink,
};

use super::Held;
use crate::{
    arrangement::{Message, Parameter, end, harmony},
    clock::Clock,
    graph,
    own::{self, OwnInstrument},
    player::STEP,
    quality::Quality,
};

/// The instruments whose sound comes from a node of Tonemill.
fn held() -> impl Iterator<Item = InstrumentId> {
    InstrumentId::ALL.into_iter().filter(|&id| Held::plays(id))
}

/// Those whose notes last as long as they are held.
fn steady() -> impl Iterator<Item = InstrumentId> {
    held().filter(|id| id.definition().profile.sustain > 0.0)
}

fn of(element: Element) -> impl Iterator<Item = InstrumentId> {
    held().filter(move |id| id.definition().element == element)
}

/// Notes that the composer lets this element hold together.
const fn chord(element: Element) -> &'static [u8] {
    match element {
        Element::Pads => &[53, 57, 60, 64],
        Element::Drone => &[50, 57],
        _ => &[38],
    }
}

/// The frequency of a key of a keyboard, in hertz.
fn hertz(pitch: u8) -> f64 {
    440.0 * ((f64::from(pitch) - 69.0) / 12.0).exp2()
}

/// One instrument alone, with a profile that a test can change.
struct Solo {
    held: Held,
    node: NodeId,
    control: ControlSide<f32>,
    audio: AudioSide<f32>,
    clock: Clock,
    element: Element,
    profile: Profile,
    brightness: f32,
    now: Transport,
    tempo: Tempo,
    plan: HarmonicPlan,
    /// The notes that are held, with their keys.
    playing: Vec<(u8, NoteId)>,
    /// How many notes have begun.
    begun: u32,
}

impl Solo {
    fn new(id: InstrumentId) -> Self {
        Self::with(id, &id.definition().profile, 0.5)
    }

    /// With this profile and this brightness from the first moment on.
    fn with(id: InstrumentId, profile: &Profile, brightness: f32) -> Self {
        let node = NodeId::from_name("held");
        let out = NodeId::from_name("out");
        let clock = Clock::new(SampleTime(0), Rate::CLOCK);
        assert!(Held::plays(id), "a node of Tonemill plays it");
        let tempo = Music::default().transport.tempo();
        let now = Transport::start(tempo);
        let (held, spec) = Held::new(node, id, now, |_| *profile, brightness);
        let mut graph = Graph::default();
        graph.nodes.insert(node, spec);
        graph.nodes.insert(out, NodeSpec::new(sink::NAME));
        let edge = Edge::new((node, own::OUT), (out, sink::IN));
        graph.edges.insert(EdgeId::from_name("heard"), edge);

        let step = ControlStep::new(STEP).expect("a power of two");
        let session = Session::new(clock.sample_rate()).with_step(step);
        let session = session.with_profile(Quality::Live.profile());
        let chance = Chance::new(1);
        let types = graph::types(OwnInstrument { clock, chance });
        let (control, audio) = Core::new(session, types)
            .start(&graph)
            .expect("known types");
        let mut solo = Self {
            held,
            node,
            control,
            audio,
            clock,
            element: id.definition().element,
            profile: *profile,
            brightness,
            now,
            tempo,
            plan: Music::default().harmony,
            playing: Vec::new(),
            begun: 0,
        };
        solo.change_chord(solo.plan);
        solo
    }

    /// One that plays what the composer lets its element hold together.
    fn playing(id: InstrumentId) -> Self {
        Self::playing_as(id, &id.definition().profile)
    }

    fn playing_as(id: InstrumentId, profile: &Profile) -> Self {
        let mut solo = Self::with(id, profile, 0.5);
        for &pitch in chord(solo.element) {
            solo.press(pitch);
        }
        solo
    }

    fn change_chord(&mut self, plan: HarmonicPlan) {
        self.plan = plan;
        if self.held.hears_harmony() {
            self.send(Message::Note(self.node, harmony(&plan, self.clock)));
        }
        self.hold();
    }

    /// Starts a note at velocity 100, to which earlier ones give way if the element is one player.
    fn press(&mut self, pitch: u8) {
        if self.element.is_one_player()
            && let Some(&(last, _)) = self.playing.last()
        {
            let message = self.held.give_way(self.now.time());
            if let Some(message) = message {
                self.send(message);
            }
            self.release(last);
        }
        self.begun += 1;
        let id = NoteId(self.begun);
        self.playing.push((pitch, id));
        if self.held.plays_notes() {
            let note = Note {
                id,
                element: self.element,
                pitch: Pitch(pitch),
                velocity: Velocity(100),
            };
            let start = self.held.start(note);
            self.send(Message::Note(self.node, start));
        }
        self.hold();
    }

    fn release(&mut self, pitch: u8) {
        let is_it = |&mut (other, _): &mut (u8, NoteId)| other == pitch;
        let ended: Vec<_> = self.playing.extract_if(.., is_it).collect();
        let plays_notes = self.held.plays_notes();
        for (_, id) in ended.into_iter().filter(|_| plays_notes) {
            self.send(Message::Note(self.node, end(id, Amount::HALF)));
        }
        self.hold();
    }

    fn release_all(&mut self) {
        for (pitch, _) in self.playing.clone() {
            self.release(pitch);
        }
    }

    fn hold(&mut self) {
        let mut messages = Vec::new();
        let chord = (!self.playing.is_empty()).then_some(&self.plan.chord);
        self.held.hold(chord, |message| messages.push(message));
        for message in messages {
            self.send(message);
        }
    }

    fn send(&mut self, message: Message) {
        let time = self.clock.time(self.now.time());
        let sent = match message {
            Message::Note(node, action) => self.control.send_note(node, time, action),
            Message::Value(Parameter { node, name, place }, value) => {
                let control = &mut self.control;
                control.send_value_by_name(node, name, place, time, &value)
            }
            other => unreachable!("{other:?}"),
        };
        sent.expect("the node takes it");
    }

    /// Plays whole blocks for about this many seconds.
    fn play(&mut self, seconds: f32) -> Recording {
        let mut heard = Recording::default();
        for _ in 0..(seconds * SAMPLE_RATE as f32) as usize / BLOCK {
            self.now = self.now.steer(self.tempo);
            let (profile, is_playing) = (self.profile, !self.playing.is_empty());
            let mut messages = Vec::new();
            self.held.follow(
                self.now,
                |_| profile,
                self.brightness,
                is_playing,
                |message| messages.push(message),
            );
            for message in messages {
                self.send(message);
            }
            let mut sound = Heard(StereoBlock::SILENCE);
            self.audio.compute(BLOCK, &mut sound);
            heard.push(&sound.0);
            self.now = self.now.after_block();
        }
        let faults = self.control.take_conditions();
        assert!(faults.is_empty(), "{faults:?}");
        heard
    }

    /// Plays until the notes that were pressed have come.
    fn settle(&mut self) {
        self.play(self.profile.attack * 2.5);
    }
}

struct Heard(StereoBlock);

impl AudioIo<f32> for Heard {
    fn write(&mut self, _: NodeId, first: usize, sound: Audio<'_, f32>) {
        let [left, right] = sound.channel_array().expect("the sink is in stereo");
        for (channel, sound) in [(&mut self.0.left, left), (&mut self.0.right, right)] {
            channel[first..first + sound.len()].copy_from_slice(sound);
        }
    }
}

/// Mean power from one frequency to another on the left.
fn power(heard: &Recording, low: f64, high: f64) -> f64 {
    const LENGTH: usize = 1 << 14;
    let bin = |hertz: f64| (hertz * LENGTH as f64 / f64::from(SAMPLE_RATE)) as usize;
    let parts = heard.left.as_chunks::<LENGTH>().0;
    let powers = parts
        .iter()
        .map(|part| spectrum(part)[bin(low)..bin(high)].iter().sum::<f64>());
    powers.sum::<f64>() / parts.len() as f64
}

/// Distance between the smallest and the largest of some numbers.
fn range(numbers: &[f32]) -> f32 {
    let largest = numbers.iter().copied().fold(f32::MIN, f32::max);
    largest - numbers.iter().copied().fold(f32::MAX, f32::min)
}
