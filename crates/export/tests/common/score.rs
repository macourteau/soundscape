use std::collections::BTreeMap;

use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};

/// A MIDI file with its ticks turned into seconds.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Score {
    /// The notes of each track, by its name, in the order they end.
    pub(crate) tracks: BTreeMap<String, Vec<ScoreNote>>,
    /// Markers with their times.
    pub(crate) markers: Vec<(f64, String)>,
    /// When the last track ends.
    pub(crate) length: f64,
}

#[derive(Debug, PartialEq)]
pub(crate) struct ScoreNote {
    pub(crate) start: f64,
    pub(crate) end: f64,
    /// Start and end in ticks.
    pub(crate) ticks: (u64, u64),
    pub(crate) key: u8,
    pub(crate) velocity: u8,
    pub(crate) channel: u8,
}

/// An entry of a MIDI file.
#[derive(Debug)]
pub(crate) enum Entry {
    Name(String),
    Tempo(u32),
    Marker(String),
    NoteOn { channel: u8, key: u8, velocity: u8 },
    NoteOff { channel: u8, key: u8 },
    End,
}

impl Score {
    /// Reads a file with the library that wrote it.
    pub(crate) fn read(bytes: &[u8]) -> Self {
        let smf = Smf::parse(bytes).expect("a MIDI file");
        let Timing::Metrical(division) = smf.header.timing else {
            panic!("ticks are not beats");
        };
        let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).expect("a text");
        let mut entries = Vec::new();
        for (track, events) in smf.tracks.iter().enumerate() {
            let mut tick = 0;
            for event in events {
                tick += u64::from(event.delta.as_int());
                let entry = match event.kind {
                    TrackEventKind::Meta(MetaMessage::TrackName(name)) => Entry::Name(text(name)),
                    TrackEventKind::Meta(MetaMessage::Tempo(micros)) => {
                        Entry::Tempo(micros.as_int())
                    }
                    TrackEventKind::Meta(MetaMessage::Marker(marker)) => {
                        Entry::Marker(text(marker))
                    }
                    TrackEventKind::Meta(MetaMessage::EndOfTrack) => Entry::End,
                    TrackEventKind::Midi { channel, message } => match message {
                        MidiMessage::NoteOn { key, vel } => Entry::NoteOn {
                            channel: channel.as_int(),
                            key: key.as_int(),
                            velocity: vel.as_int(),
                        },
                        MidiMessage::NoteOff { key, .. } => Entry::NoteOff {
                            channel: channel.as_int(),
                            key: key.as_int(),
                        },
                        other => panic!("unexpected {other:?}"),
                    },
                    other => panic!("unexpected {other:?}"),
                };
                entries.push((track, tick, entry));
            }
        }
        Self::from_entries(division.as_int().into(), entries)
    }

    /// Puts entries of the form (track, tick, entry), in file order, on a time scale.
    pub(crate) fn from_entries(ticks_per_beat: u32, entries: Vec<(usize, u64, Entry)>) -> Self {
        let tempos: Vec<_> = entries
            .iter()
            .filter_map(|(_, tick, entry)| match entry {
                Entry::Tempo(micros) => Some((*tick, *micros)),
                _ => None,
            })
            .collect();
        let seconds = |tick: u64| {
            let (mut time, mut since, mut tempo) = (0.0, 0, 500_000);
            let ends = [(tick, 0)];
            for &(at, next) in tempos.iter().filter(|(at, _)| *at < tick).chain(&ends) {
                let beats = (at - since) as f64 / f64::from(ticks_per_beat);
                time += beats * f64::from(tempo) / 1e6;
                (since, tempo) = (at, next);
            }
            time
        };

        let mut score = Self::default();
        let mut name = String::new();
        let mut sounding: BTreeMap<_, (u64, u8)> = BTreeMap::new();
        for (track, tick, entry) in entries {
            match entry {
                Entry::Name(new) => {
                    name.clone_from(&new);
                    score.tracks.insert(new, Vec::new());
                }
                Entry::Tempo(_) => {}
                Entry::Marker(text) => score.markers.push((seconds(tick), text)),
                Entry::NoteOn {
                    channel,
                    key,
                    velocity,
                } => {
                    let earlier = sounding.insert((track, channel, key), (tick, velocity));
                    assert_eq!(earlier, None, "a key is struck while it is held");
                }
                Entry::NoteOff { channel, key } => {
                    let (start, velocity) =
                        sounding.remove(&(track, channel, key)).expect("a held key");
                    let notes = score.tracks.get_mut(&name).expect("a named track");
                    notes.push(ScoreNote {
                        start: seconds(start),
                        end: seconds(tick),
                        ticks: (start, tick),
                        key,
                        velocity,
                        channel,
                    });
                }
                Entry::End => score.length = score.length.max(seconds(tick)),
            }
        }
        assert_eq!(sounding.len(), 0, "notes that never end");
        score
    }
}
