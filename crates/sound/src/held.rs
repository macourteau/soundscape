//! Sounds that last, on nodes of Tonemill: noise, tuned noise, and all that is made of partials.
//!
//! The [`values`] of the parameters follow from the profile of the instrument at each moment. So they
//! drift with it, and an instrument turns into another one by them alone.

#[cfg(test)]
mod tests;
mod values;

use soundscape_engine::{
    Transport,
    audio::{BLOCK, SAMPLE_RATE},
    element::Element,
    event::Note,
    harmony::{Chord, PitchClass},
    instruments::{BRIGHTNESS_RANGE, InstrumentId, Method, Profile},
    time::SampleTime,
};
use tonemill::{
    Amount, NoteAction, NoteId, Pitch,
    graph::{NodeId, NodeSpec},
    nodes::{additive, noise, synthesizer::StartPhase, tuned_noise},
    unit::Unit,
};

use crate::{
    arrangement::{self, Message, Parameter},
    dial::Dial,
};

/// Ticks for which a profile stays as it is, as for the sends.
const STAYS: u64 = 32 * BLOCK as u64;

/// Octaves by which the high cut may be off while it moves with the tide or with the brightness.
const CLOSE: f32 = 0.01;

/// Seconds in which the notes of tuned noise come, and in which they fall by 60 dB. It hands over from
/// chord to chord more slowly than an instrument that plays the notes.
const FOLLOWS: [f32; 2] = [5.0, 7.5];

/// What tells the node of a track with such a sound how to play.
#[derive(Debug)]
pub(crate) struct Held {
    node: NodeId,
    element: Element,
    method: Method,
    /// One for each of the values.
    dials: Vec<Dial>,
    /// The time in which released notes fade.
    release: Dial,
    /// Until when they give way to another note, and in which time they do.
    gives_way: Option<(SampleTime, f32)>,
    profile: Profile,
    /// The stretch of [`STAYS`] ticks that the profile is for.
    stretch: u64,
    /// The octaves by which the high cut is open further than in the profile.
    opening: f32,
    /// How far noise that is switched on or off has come, from 0 to 1.
    presence: f32,
    /// The keys of the chord that tuned noise plays.
    chord: Vec<(u8, NoteId)>,
    /// How many notes it has begun.
    begun: u64,
}

impl Held {
    /// Whether such a node plays the instrument. For the others, Soundscape has one of its own.
    pub(crate) fn plays(id: InstrumentId) -> bool {
        matches!(
            id.method(),
            Method::Noise | Method::TunedNoise | Method::Harmonic
        )
    }

    /// For the node of a track that begins in this block, and the node itself. `profile` says what the
    /// instrument is at a moment.
    pub(crate) fn new(
        node: NodeId,
        id: InstrumentId,
        now: Transport,
        profile: impl FnOnce(SampleTime) -> Profile,
        brightness: f32,
    ) -> (Self, NodeSpec) {
        let stretch = now.time().0 / STAYS;
        let profile = profile(SampleTime(stretch * STAYS));
        let mut held = Self {
            node,
            element: id.definition().element,
            method: id.method(),
            dials: Vec::new(),
            // All nodes that play notes have the same name for it.
            release: Dial::number(Parameter::new(node, additive::RELEASE), Unit::Seconds),
            gives_way: None,
            profile,
            stretch,
            opening: opening(&profile, now, brightness),
            presence: 0.0,
            chord: Vec::new(),
            begun: 0,
        };
        let dial = |value: &values::Value| {
            let parameter = Parameter {
                node,
                name: value.name,
                place: value.place,
            };
            Dial::number(parameter, value.unit)
        };
        held.dials = held.values().iter().map(dial).collect();
        let mut spec = held.spec();
        held.send_values(now.time(), |message| {
            if let Message::Value(Parameter { name, place, .. }, value) = message {
                spec.values.insert_by_name(name, place, value);
            }
        });
        (held, spec)
    }

    /// The node without its values.
    fn spec(&self) -> NodeSpec {
        match self.method {
            Method::Noise => NodeSpec::new(noise::NAME),
            // One for each pitch class.
            Method::TunedNoise => {
                NodeSpec::new(tuned_noise::NAME).with_setting(tuned_noise::VOICES, 12)
            }
            // Enough for a chord of five and what is left of the one before it.
            _ => {
                let node = NodeSpec::new(additive::NAME).with_setting(additive::VOICES, 10);
                match self.element {
                    // It lies below what other elements play and cannot hear them.
                    Element::Drone => {
                        node.with_value(additive::BEATING, additive::Beating::GivesWayToChord)
                    }
                    // Every note then begins alike.
                    Element::Bass => node.with_value(additive::START_PHASE, StartPhase::Fixed),
                    _ => node,
                }
            }
        }
    }

    /// Whether the node knows the harmony. Noise has no pitch.
    pub(crate) fn hears_harmony(&self) -> bool {
        self.method != Method::Noise
    }

    /// Whether the node plays the notes of the composer. Noise has none, and tuned noise
    /// [holds](Self::hold) those of the chord.
    pub(crate) fn plays_notes(&self) -> bool {
        self.method == Method::Harmonic
    }

    /// The start of a note, with the velocity that makes it as loud as its profile says.
    pub(crate) fn start(&self, note: Note) -> NoteAction {
        let mut action = arrangement::start(note);
        if let NoteAction::Start {
            pitch, velocity, ..
        } = &mut action
        {
            let [hertz, played] = [pitch.hertz(), velocity.get()].map(|number| number as f32);
            let played = values::velocity(&self.profile, self.element, self.opening, hertz, played);
            *velocity = Amount::clamped(played.into());
        }
        action
    }

    /// Moves the values to where they are in the block that starts now. `profile` says what the
    /// instrument is at a moment, and `is_playing` whether it holds a note.
    pub(crate) fn follow(
        &mut self,
        now: Transport,
        profile: impl FnOnce(SampleTime) -> Profile,
        brightness: f32,
        is_playing: bool,
        send: impl FnMut(Message),
    ) {
        let stretch = now.time().0 / STAYS;
        let stays = stretch == self.stretch;
        if !stays {
            self.profile = profile(SampleTime(stretch * STAYS));
            self.stretch = stretch;
        }
        let opening = opening(&self.profile, now, brightness);
        let presence = self.come_or_go(is_playing);
        let rests = (opening - self.opening).abs() <= CLOSE
            && presence.to_bits() == self.presence.to_bits();
        if stays && rests {
            self.send_release(now.time(), send);
            return;
        }
        (self.opening, self.presence) = (opening, presence);
        self.send_values(now.time(), send);
    }

    /// Goes on with another profile at once, because the instrument begins to turn into another one.
    /// Notes that start in the same block already belong to it.
    pub(crate) fn turn(
        &mut self,
        now: Transport,
        profile: &Profile,
        brightness: f32,
        send: impl FnMut(Message),
    ) {
        self.profile = *profile;
        self.opening = opening(&self.profile, now, brightness);
        self.send_values(now.time(), send);
    }

    fn send_values(&mut self, now: SampleTime, mut send: impl FnMut(Message)) {
        self.send_release(now, &mut send);
        let values = self.values();
        for (dial, value) in self.dials.iter_mut().zip(values) {
            dial.set(value.number).into_iter().for_each(&mut send);
        }
    }

    fn values(&self) -> Vec<values::Value> {
        match self.method {
            Method::Noise => values::noise(&self.profile, self.presence),
            Method::TunedNoise => values::tuned_noise(&self.profile, self.opening),
            _ => values::partials(&self.profile, self.element, self.opening),
        }
    }

    fn send_release(&mut self, now: SampleTime, send: impl FnMut(Message)) {
        self.gives_way.take_if(|(until, _)| *until <= now);
        let release = match self.gives_way {
            Some((_, seconds)) => seconds,
            None => match self.method {
                Method::Noise => return,
                Method::TunedNoise => FOLLOWS[1],
                _ => values::release(&self.profile),
            },
        };
        self.release.set(release).into_iter().for_each(send);
    }

    /// Where noise is on its way after a block. It has no notes, so its level has to come and go.
    fn come_or_go(&self, is_playing: bool) -> f32 {
        const SECONDS: f32 = BLOCK as f32 / SAMPLE_RATE as f32;
        /// Time constants until 99% of the way is done.
        const TO_99: f32 = 4.6;
        if self.method != Method::Noise {
            return 1.0;
        }
        let (target, takes) = if is_playing {
            (1.0, self.profile.attack)
        } else {
            (0.0, self.profile.release)
        };
        let left = (self.presence - target) * (-TO_99 * SECONDS / takes).exp();
        if left.abs() < 1e-5 {
            target
        } else {
            target + left
        }
    }

    /// Lets what sounds give way to a note that starts now, here or in the track that takes over.
    pub(crate) fn give_way(&mut self, now: SampleTime) -> Option<Message> {
        /// Seconds in which it does for each second of the attack of the note. That leaves a short dip
        /// between them, as where a finger comes back to a string.
        const GIVES_WAY: f32 = 0.35;
        /// A fall by 60 dB takes so many times as long as one to a fifth. After that it goes on in the
        /// usual time, and what is left rings under the next note.
        const TO_A_FIFTH: f32 = 4.3;

        let seconds = GIVES_WAY * self.profile.attack;
        let until = now + (seconds * SAMPLE_RATE as f32) as u64;
        self.gives_way = Some((until, seconds * TO_A_FIFTH));
        self.release.set(seconds * TO_A_FIFTH)
    }

    /// Lets tuned noise play the notes of a chord, or none. Those that it plays already go on.
    pub(crate) fn hold(&mut self, chord: Option<&Chord>, mut send: impl FnMut(Message)) {
        /// Far above the ids of the composer.
        const FIRST: u64 = 1 << 40;
        /// All notes lie in the octave above this key, an A.
        const LOWEST: u8 = 57;

        if self.method != Method::TunedNoise {
            return;
        }
        let key = |class: PitchClass| LOWEST + (class.above(PitchClass::C) + 3) % 12;
        let tones = chord.into_iter().flat_map(|chord| chord.tones.iter());
        let keys: Vec<u8> = tones.map(key).collect();
        let node = self.node;
        self.chord.retain(|&(key, id)| {
            let stays = keys.contains(&key);
            if !stays {
                let velocity = Amount::HALF;
                send(Message::Note(node, NoteAction::End { id, velocity }));
            }
            stays
        });
        for key in keys {
            if self.chord.iter().any(|(other, _)| *other == key) {
                continue;
            }
            let id = NoteId(FIRST + self.begun);
            self.begun += 1;
            self.chord.push((key, id));
            let start = NoteAction::Start {
                id,
                pitch: Pitch::new(key.into()).expect("it is a key of a keyboard"),
                velocity: Amount::ONE,
            };
            send(Message::Note(node, start));
        }
    }
}

/// The octaves by which the high cut is open further than in the profile.
fn opening(profile: &Profile, now: Transport, brightness: f32) -> f32 {
    BRIGHTNESS_RANGE * (brightness - 0.5) + profile.tide(now)
}
