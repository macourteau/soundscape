use std::io::{self, Write};

use midly::{
    Format, Header, MetaMessage, MidiMessage, Smf, Timing, Track, TrackEvent, TrackEventKind,
};
use soundscape_engine::{
    Transport,
    element::{Element, PerElement},
    event::{Event, NoteId},
    time::Tempo,
};

use crate::words;

/// Ticks in one beat.
const TICKS_PER_BEAT: u16 = 960;

/// Distance on the [`Transport`] that lasts one tick.
const TICK: u64 = Transport::BEAT / TICKS_PER_BEAT as u64;

/// The notes of a stretch, on one MIDI track per element that plays notes.
///
/// MIDI stores its tracks one after the other, so the notes are kept until the end. An hour of them
/// takes well under a megabyte.
pub(crate) struct MidiFile {
    start: Transport,
    /// Tempos, in microseconds per beat, with their ticks.
    tempos: Vec<(u32, u32)>,
    /// Instrument changes with their ticks.
    markers: Vec<(u32, String)>,
    sounding: Vec<Sounding>,
    tracks: PerElement<Vec<(u32, MidiMessage)>>,
}

/// A note that is not released yet.
struct Sounding {
    id: NoteId,
    element: Element,
    key: u8,
    velocity: u8,
    tick: u32,
}

/// The MIDI channel of an element, or none for noise, which has no notes to write down.
const fn channel(element: Element) -> Option<u8> {
    match element {
        Element::Noise | Element::TunedNoise => None,
        Element::Drone => Some(0),
        Element::Pads => Some(1),
        Element::Bass => Some(2),
        Element::Bells => Some(3),
        Element::Leads => Some(4),
        // The channel that MIDI reserves for percussion.
        Element::Percussion => Some(9),
    }
}

impl MidiFile {
    /// An empty file whose first tick is at `start`.
    pub(crate) fn new(start: Transport) -> Self {
        Self {
            start,
            tempos: Vec::new(),
            markers: Vec::new(),
            sounding: Vec::new(),
            tracks: PerElement::default(),
        }
    }

    /// The tick nearest to a moment. Ticks follow the beat of the engine, so notes on a beat are on
    /// it in the file, and no rounding builds up.
    fn tick(&self, now: Transport) -> u32 {
        let distance = now.position() - self.start.position();
        ((distance + TICK / 2) / TICK) as u32
    }

    /// Takes in the event that happens now. Events come in order.
    pub(crate) fn add(&mut self, now: Transport, event: Event) {
        let tick = self.tick(now);
        match event {
            Event::Tempo(tempo) => self.tempos.push((tick, micros_per_beat(tempo))),
            Event::Instrument {
                element,
                instrument,
                gradual,
            } if channel(element).is_some() => {
                let element = format!("{}: ", words(element));
                // The one it grows out of does not count if both belong to where the file starts.
                self.markers
                    .pop_if(|(at, text)| gradual && *at == tick && text.starts_with(&element));
                let text = format!("{element}{}", words(instrument));
                self.markers.push((tick, text));
            }
            Event::NoteOn(note) => {
                let key = note.pitch.0.min(127);
                // MIDI cannot tell two notes of the same key apart, so the earlier one ends here.
                self.release(tick, |held| held.element == note.element && held.key == key);
                self.sounding.push(Sounding {
                    id: note.id,
                    element: note.element,
                    key,
                    velocity: note.velocity.0.clamp(1, 127),
                    tick,
                });
            }
            Event::NoteOff { id, .. } => self.release(tick, |held| held.id == id),
            Event::Harmony(_)
            | Event::Instrument { .. }
            | Event::ShortEcho(_)
            | Event::LongEcho(_) => {}
        }
    }

    /// Writes down the sounding notes that `ends` picks. A note that ends as it starts is dropped.
    fn release(&mut self, tick: u32, ends: impl Fn(&Sounding) -> bool) {
        for note in self.sounding.extract_if(.., |note| ends(note)) {
            if note.tick < tick {
                let (key, vel) = (note.key.into(), note.velocity.into());
                let track = &mut self.tracks[note.element];
                track.push((note.tick, MidiMessage::NoteOn { key, vel }));
                let vel = 0.into();
                track.push((tick, MidiMessage::NoteOff { key, vel }));
            }
        }
    }

    /// Ends every note still sounding at `end` and writes the file.
    pub(crate) fn finish(mut self, end: Transport, out: impl Write) -> io::Result<()> {
        let end = self.tick(end);
        self.release(end, |_| true);

        let tempos = self.tempos.iter();
        let tempos = tempos.map(|&(tick, micros)| (tick, MetaMessage::Tempo(micros.into())));
        let markers = self.markers.iter();
        let markers = markers.map(|(tick, text)| (*tick, MetaMessage::Marker(text.as_bytes())));
        let mut conductor: Vec<_> = tempos.chain(markers).collect();
        conductor.sort_by_key(|&(tick, _)| tick);
        let conductor = conductor.into_iter();
        let conductor = conductor.map(|(tick, message)| (tick, TrackEventKind::Meta(message)));

        let mut smf = Smf::new(Header {
            format: Format::Parallel,
            timing: Timing::Metrical(TICKS_PER_BEAT.into()),
        });
        smf.tracks.push(track("soundscape", conductor, end));
        let names = PerElement::from_fn(words);
        for (element, events) in self.tracks.iter_mut() {
            let Some(channel) = channel(element) else {
                continue;
            };
            // A key is released before it is struck again on the same tick.
            events.sort_by_key(|&(tick, message)| {
                (tick, matches!(message, MidiMessage::NoteOn { .. }))
            });
            let channel = channel.into();
            let events = events
                .iter()
                .map(|&(tick, message)| (tick, TrackEventKind::Midi { channel, message }));
            smf.tracks.push(track(&names[element], events, end));
        }
        smf.write_std(out)
    }
}

/// A named track from events in order, each with its tick.
fn track<'a>(
    name: &'a str,
    events: impl Iterator<Item = (u32, TrackEventKind<'a>)>,
    end: u32,
) -> Track<'a> {
    let name = MetaMessage::TrackName(name.as_bytes());
    let first = (0, TrackEventKind::Meta(name));
    let last = (end, TrackEventKind::Meta(MetaMessage::EndOfTrack));
    let mut previous = 0;
    let events = [first].into_iter().chain(events).chain([last]);
    let events = events.map(|(tick, kind)| {
        let delta = (tick - previous).into();
        previous = tick;
        TrackEvent { delta, kind }
    });
    events.collect()
}

/// Length of a beat in microseconds, the form in which MIDI stores a tempo.
fn micros_per_beat(tempo: Tempo) -> u32 {
    let milli_bpm = u64::from(tempo.milli_bpm());
    ((60_000_000_000 + milli_bpm / 2) / milli_bpm) as u32
}

#[cfg(test)]
mod tests {
    use soundscape_engine::{
        audio::SAMPLE_RATE,
        event::{Note, Velocity},
        harmony::Pitch,
        instruments::InstrumentId,
        time::SampleTime,
    };

    use super::*;
    use crate::score::{Score, ScoreNote};

    const SECOND: u64 = SAMPLE_RATE as u64;

    fn note_on(id: u32, element: Element, pitch: u8) -> Event {
        Event::NoteOn(Note {
            id: NoteId(id),
            element,
            pitch: Pitch(pitch),
            velocity: Velocity(90),
        })
    }

    fn note_off(id: u32, element: Element) -> Event {
        Event::NoteOff {
            element,
            id: NoteId(id),
        }
    }

    /// Writes a file at a steady tempo that starts at second 100 and ends at sample `end` after
    /// that.
    fn write(tempo: Tempo, events: &[(u64, Event)], end: u64) -> Score {
        let start = Transport::start(tempo).at(SampleTime(100 * SECOND));
        let after = |samples| start.at(start.time() + samples);
        let mut midi = MidiFile::new(start);
        midi.add(start, Event::Tempo(tempo));
        for &(time, event) in events {
            midi.add(after(time), event);
        }
        read(midi, after(end))
    }

    fn read(midi: MidiFile, end: Transport) -> Score {
        let mut bytes = Vec::new();
        midi.finish(end, &mut bytes).expect("a written file");
        Score::read(&bytes)
    }

    fn notes(score: &Score, track: &str) -> Vec<(u64, u64, u8)> {
        let note = |note: &ScoreNote| (note.ticks.0, note.ticks.1, note.key);
        score.tracks[track].iter().map(note).collect()
    }

    #[test]
    fn one_track_for_each_element_that_plays_notes() {
        let all = Element::ALL.map(|element| (SECOND, note_on(element as u32, element, 60)));
        let score = write(Tempo::from_bpm(60), &all, 2 * SECOND);
        let names: Vec<_> = score.tracks.keys().map(String::as_str).collect();
        let expected = "bass bells drone leads pads percussion soundscape";
        assert_eq!(names.join(" "), expected);
        for name in expected.split(' ').filter(|name| *name != "soundscape") {
            assert_eq!(notes(&score, name), [(960, 1920, 60)], "{name}");
            assert_eq!(score.tracks[name][0].velocity, 90);
        }
        let percussion = score.tracks["percussion"][0].channel;
        assert_eq!(percussion, 9);
    }

    #[test]
    fn notes_on_the_beat_stay_there_and_in_time_while_the_tempo_glides() {
        // Starts within a beat, and glides for 20 seconds from block to block as the engine does.
        let [from, to] = [40_003, 115_009].map(|t| Tempo::try_from(t).expect("a valid tempo"));
        let start = Transport::start(from).at(SampleTime(1_234_567));
        let mut midi = MidiFile::new(start);
        midi.add(start, Event::Tempo(from));
        let first_beat = start.position().div_ceil(Transport::BEAT);
        let (mut now, mut times) = (start, Vec::new());
        for _ in 0..375 * 60 {
            let next = now.steer(to);
            if next.tempo() != now.tempo() {
                midi.add(next, Event::Tempo(next.tempo()));
            }
            let samples = (0..128).map(|sample| next.at(next.time() + sample));
            for sample in samples {
                let beat = first_beat + times.len() as u64;
                if sample.position() >= beat * Transport::BEAT {
                    let id = times.len() as u32;
                    midi.add(sample, note_on(id, Element::Bass, id as u8));
                    times.push((sample.time() - start.time()) as f64 / SECOND as f64);
                }
            }
            now = next.after_block();
        }
        let score = read(midi, now);
        let bass = &score.tracks["bass"];
        assert!(times.len() > 80);
        assert_eq!(bass.len(), times.len());
        for (index, (note, time)) in bass.iter().zip(times).enumerate() {
            assert_eq!(note.ticks.0 - bass[0].ticks.0, 960 * index as u64);
            assert!((note.start - time).abs() < 0.001, "beat {index}");
        }
    }

    #[test]
    fn moments_are_rounded_to_the_nearest_tick() {
        // At a tempo of 60, a tick lasts 50 samples.
        let events = [24, 25, 74, 75].map(|time| (time, note_on(time as u32, Element::Pads, 60)));
        let score = write(Tempo::from_bpm(60), &events, SECOND);
        assert_eq!(
            notes(&score, "pads"),
            [(0, 1, 60), (1, 2, 60), (2, 960, 60)]
        );
        assert_eq!(micros_per_beat(Tempo::from_bpm(97)), 618_557);
    }

    #[test]
    fn instrument_changes_are_marked() {
        let change = |element| Event::Instrument {
            element,
            instrument: InstrumentId::ALL[0],
            gradual: false,
        };
        let events = [(0, change(Element::Noise)), (SECOND, change(Element::Pads))];
        let markers = write(Tempo::MAX, &events, 2 * SECOND).markers;
        assert_eq!(markers.len(), 1);
        assert!((markers[0].0 - 1.0).abs() < 0.001);
        let name = words(InstrumentId::ALL[0]);
        assert_eq!(markers[0].1, format!("pads: {name}"));
    }

    #[test]
    fn same_key_struck_again_ends_the_earlier_note_only() {
        // At a tempo of 120, a second has 1920 ticks.
        let pads = Element::Pads;
        let events = [
            (0, note_on(1, pads, 60)),
            (0, note_on(2, Element::Bells, 60)),
            (SECOND, note_on(3, pads, 60)),
            (2 * SECOND, note_off(1, pads)),
            (3 * SECOND, note_off(3, pads)),
        ];
        let score = write(Tempo::from_bpm(120), &events, 4 * SECOND);
        assert_eq!(notes(&score, "pads"), [(0, 1920, 60), (1920, 5760, 60)]);
        assert_eq!(notes(&score, "bells"), [(0, 7680, 60)]);
    }

    #[test]
    fn note_that_ends_where_the_stretch_starts_is_dropped() {
        let drone = Element::Drone;
        let events = [(0, note_on(1, drone, 40)), (0, note_off(1, drone))];
        assert_eq!(notes(&write(Tempo::MAX, &events, SECOND), "drone"), []);
    }

    #[test]
    fn file_lasts_as_long_as_the_stretch() {
        let score = write(Tempo::MIN, &[], 10 * SECOND);
        assert!((score.length - 10.0).abs() < 0.002, "{}", score.length);
    }
}
