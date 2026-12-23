use std::io::{self, Write};

use midly::{
    Format, Header, MetaMessage, MidiMessage, Smf, Timing, Track, TrackEvent, TrackEventKind,
};
use soundscape_engine::{
    audio::SAMPLE_RATE,
    element::{Element, PerElement},
    event::{Event, NoteId, TimedEvent},
    time::{SampleTime, Tempo},
};

use crate::words;

/// Ticks in one beat.
const TICKS_PER_BEAT: u16 = 960;

/// The clock counts in units of which a tick holds as many as a beat holds microseconds. A sample
/// is then a whole number of units too, and no rounding builds up.
const UNITS_PER_SAMPLE: i64 = 1_000_000 * TICKS_PER_BEAT as i64 / SAMPLE_RATE as i64;

/// The notes of a stretch, on one MIDI track per element that plays notes.
///
/// MIDI stores its tracks one after the other, so the notes are kept until the end. An hour of them
/// takes well under a megabyte.
pub(crate) struct MidiFile {
    start: SampleTime,
    clock: Clock,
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
    pub(crate) fn new(start: SampleTime) -> Self {
        Self {
            start,
            clock: Clock::new(),
            tempos: Vec::new(),
            markers: Vec::new(),
            sounding: Vec::new(),
            tracks: PerElement::default(),
        }
    }

    /// Takes in the next event. Events come in the order they happen.
    pub(crate) fn add(&mut self, timed: &TimedEvent) {
        let time = timed.time - self.start;
        let tick = self.clock.tick(time);
        match timed.event {
            Event::Tempo(tempo) => {
                self.clock.set_tempo(time, tempo);
                self.tempos.push((tick, self.clock.micros_per_beat));
            }
            Event::Instrument {
                element,
                instrument,
            } if channel(element).is_some() => {
                let text = format!("{}: {}", words(element), words(instrument));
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
            Event::Harmony(_) | Event::Instrument { .. } => {}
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
    pub(crate) fn finish(mut self, end: SampleTime, out: impl Write) -> io::Result<()> {
        let end = self.clock.tick(end - self.start);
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

/// Turns time into ticks while the tempo changes.
///
/// MIDI places a tempo change on a whole tick. The clock keeps track of when a player reaches that
/// tick, so that the small shift is made up by the next note and notes stay in time with the audio.
struct Clock {
    /// Tick of the last tempo change.
    tick: u32,
    /// When a player reaches that tick, in units from the start.
    reached: i64,
    micros_per_beat: u32,
}

impl Clock {
    /// A clock at the tempo that MIDI assumes until told otherwise.
    const fn new() -> Self {
        Self {
            tick: 0,
            reached: 0,
            micros_per_beat: 500_000,
        }
    }

    /// The tick nearest to a time in samples from the start.
    fn tick(&self, time: u64) -> u32 {
        let micros = i64::from(self.micros_per_beat);
        let since = time.cast_signed() * UNITS_PER_SAMPLE - self.reached;
        // Just after a tempo change, `reached` may lie up to half a tick ahead.
        self.tick + ((since + micros / 2).max(0) / micros) as u32
    }

    fn set_tempo(&mut self, time: u64, tempo: Tempo) {
        let tick = self.tick(time);
        self.reached += i64::from(tick - self.tick) * i64::from(self.micros_per_beat);
        self.tick = tick;
        let milli_bpm = u64::from(tempo.milli_bpm());
        self.micros_per_beat = ((60_000_000_000 + milli_bpm / 2) / milli_bpm) as u32;
    }
}

#[cfg(test)]
mod tests {
    use soundscape_engine::{
        event::{Note, Velocity},
        harmony::Pitch,
        instruments::InstrumentId,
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

    /// Writes a file that starts at second 100 and ends at sample `end` after that.
    fn write(events: &[(u64, Event)], end: u64) -> Score {
        let start = SampleTime(100 * SECOND);
        let mut midi = MidiFile::new(start);
        for &(time, event) in events {
            let time = start + time;
            midi.add(&TimedEvent { time, event });
        }
        let mut bytes = Vec::new();
        midi.finish(start + end, &mut bytes)
            .expect("a written file");
        Score::read(&bytes)
    }

    fn notes(score: &Score, track: &str) -> Vec<(u64, u64, u8)> {
        let note = |note: &ScoreNote| (note.ticks.0, note.ticks.1, note.key);
        score.tracks[track].iter().map(note).collect()
    }

    #[test]
    fn one_track_for_each_element_that_plays_notes() {
        let tempo = (0, Event::Tempo(Tempo::from_bpm(60)));
        let all = Element::ALL.map(|element| (SECOND, note_on(element as u32, element, 60)));
        let score = write(&[&[tempo], &all[..]].concat(), 2 * SECOND);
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
    fn notes_follow_a_gliding_tempo_without_drifting() {
        // Notes on every beat while the tempo rises in odd steps from block to block, as the
        // engine does it: a block advances the beat by its tempo.
        let beat = 60_000 * SECOND;
        let (mut position, mut next_beat, mut events) = (0, 0, Vec::new());
        let mut times = Vec::new();
        for block in 0..375 * 60 {
            let start = block * 128;
            let milli_bpm = 40_003 + block.min(7000) * 11;
            let tempo = Tempo::try_from(milli_bpm as u32).expect("a valid tempo");
            if block <= 7000 {
                events.push((start, Event::Tempo(tempo)));
            }
            let until = (next_beat * beat - position).div_ceil(milli_bpm);
            if until < 128 {
                let id = next_beat as u32;
                events.push((start + until, note_on(id, Element::Bass, id as u8)));
                times.push((start + until) as f64 / SECOND as f64);
                next_beat += 1;
            }
            position += milli_bpm * 128;
        }
        let score = write(&events, 60 * SECOND);
        let bass = &score.tracks["bass"];
        assert_eq!(bass.len(), times.len());
        for (index, (note, time)) in bass.iter().zip(times).enumerate() {
            let away = note.ticks.0.abs_diff(960 * index as u64);
            assert!(away <= 1, "beat {index}: {away} ticks away");
            assert!((note.start - time).abs() < 0.001, "beat {index}");
        }
    }

    #[test]
    fn clock_rounds_to_the_nearest_tick_and_tempo() {
        // At the default tempo of 120, a tick lasts 25 samples.
        let mut clock = Clock::new();
        assert_eq!([12, 13, 37, 38].map(|time| clock.tick(time)), [0, 1, 1, 2]);
        clock.set_tempo(0, Tempo::from_bpm(97));
        assert_eq!(clock.micros_per_beat, 618_557);
    }

    #[test]
    fn instrument_changes_are_marked() {
        let change = |element| Event::Instrument {
            element,
            instrument: InstrumentId::ALL[0],
        };
        let events = [(0, change(Element::Noise)), (SECOND, change(Element::Pads))];
        let markers = write(&events, 2 * SECOND).markers;
        assert_eq!(markers.len(), 1);
        assert!((markers[0].0 - 1.0).abs() < 0.001);
        let name = words(InstrumentId::ALL[0]);
        assert_eq!(markers[0].1, format!("pads: {name}"));
    }

    #[test]
    fn same_key_struck_again_ends_the_earlier_note_only() {
        // At the default tempo of 120, a second has 1920 ticks.
        let pads = Element::Pads;
        let events = [
            (0, note_on(1, pads, 60)),
            (0, note_on(2, Element::Bells, 60)),
            (SECOND, note_on(3, pads, 60)),
            (2 * SECOND, note_off(1, pads)),
            (3 * SECOND, note_off(3, pads)),
        ];
        let score = write(&events, 4 * SECOND);
        assert_eq!(notes(&score, "pads"), [(0, 1920, 60), (1920, 5760, 60)]);
        assert_eq!(notes(&score, "bells"), [(0, 7680, 60)]);
    }

    #[test]
    fn note_that_ends_where_the_stretch_starts_is_dropped() {
        let drone = Element::Drone;
        let events = [(0, note_on(1, drone, 40)), (0, note_off(1, drone))];
        assert_eq!(notes(&write(&events, SECOND), "drone"), []);
    }

    #[test]
    fn file_lasts_as_long_as_the_stretch() {
        let score = write(&[(0, Event::Tempo(Tempo::MIN))], 10 * SECOND);
        assert!((score.length - 10.0).abs() < 0.002, "{}", score.length);
    }
}
