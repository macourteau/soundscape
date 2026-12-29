use std::io::{self, BufWriter};

use soundscape_engine::{
    Engine,
    audio::{BLOCK, SAMPLE_RATE, StereoBlock},
    mixer::BusId,
    time::SampleTime,
};
use soundscape_session::{LoggedChange, play};

use crate::{
    envelope::{Envelope, FADE},
    midi::MidiFile,
    storage::Storage,
    wav::WavFiles,
    words,
};

const SECOND: u64 = SAMPLE_RATE as u64;

/// Output below this peak, 80 dB under full scale, is nearly silent.
const NEARLY_SILENT: f32 = 1e-4;

/// How long the output must stay nearly silent before a finished piece ends. Longer than the short
/// echoes take to bring back a sound. The long one may take 32 seconds, and a repeat after such a
/// pause would come too late to belong to the piece.
const SILENCE: u64 = 3 * SECOND;

/// The longest that a finished piece rings out. It fades away if it is still heard by then.
const LONGEST_RING_OUT: u64 = 180 * SECOND;

/// How a stretch begins and ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manner {
    /// The notes and tails that were heard, with a short fade at each end. In MIDI, a note already sounding starts
    /// with the file, and one still sounding at the end stops there.
    AsHeard,
    /// Starts from silence, with long notes started again. At the end every note is released, no
    /// new ones begin and the sound rings out, so the files are longer than the stretch.
    FinishedPiece,
}

/// Which files to write. All of them start together. They also end together, except that the notes
/// of a finished piece end where they are released, before it has rung out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Contents {
    /// The finished mix, in `mix.wav`.
    pub mix: bool,
    /// One file per element, reverb and echo, such as `tuned-noise.wav`. They add up to the mix
    /// before the master's effects.
    pub stems: bool,
    /// The notes, in `notes.mid`.
    pub midi: bool,
}

/// An export in progress.
///
/// Call [`render`](Self::render) until [`is_done`](Self::is_done), then [`finish`](Self::finish).
pub struct Export<S: Storage> {
    engine: Engine,
    /// The changes that belong to the stretch.
    changes: Vec<LoggedChange>,
    end: SampleTime,
    /// The latest possible end of the files.
    latest: SampleTime,
    envelope: Envelope,
    /// Ticks since the end of the stretch that were nearly silent, up to now.
    silence: u64,
    audio: Vec<Part<S>>,
    midi: Option<MidiFile>,
    storage: S,
}

/// A finished export.
#[derive(Debug)]
pub struct Finished<S> {
    /// Holds the files.
    pub storage: S,
    /// Names of the audio files with samples beyond full scale, which were cut off there. The
    /// master keeps the mix below it, but nothing keeps a stem.
    pub clipped: Vec<String>,
}

/// What an audio file holds.
#[derive(Clone, Copy)]
enum Source {
    Mix,
    Stem(BusId),
}

impl Source {
    fn name(self) -> String {
        match self {
            Self::Mix => "mix".into(),
            Self::Stem(BusId::Element(element)) => words(element).replace(' ', "-"),
            Self::Stem(BusId::Reverb) => "reverb".into(),
            Self::Stem(BusId::Echo) => "echo".into(),
            Self::Stem(BusId::PingPongEcho) => "ping-pong-echo".into(),
            Self::Stem(BusId::LongEcho) => "long-echo".into(),
        }
    }

    fn block(self, engine: &Engine) -> &StereoBlock {
        match self {
            Self::Mix => engine.output(),
            Self::Stem(stem) => engine.stem(stem),
        }
    }
}

/// One audio file and the sound that goes into it.
struct Part<S: Storage> {
    source: Source,
    files: WavFiles<S>,
    /// Samples still to come from before the stretch, because the engine is late.
    early: usize,
    /// The sample to be written next, counted from the start of the timeline.
    next: u64,
}

impl<S: Storage> Export<S> {
    /// Starts an export of the stretch that begins where `engine` is.
    ///
    /// The end is rounded up to a whole block. Of the changes, those from the start of the stretch
    /// to its end apply. Later ones do not belong to it, even while it rings out.
    ///
    /// The audio files have the rate of the engine.
    ///
    /// # Errors
    ///
    /// When a file cannot be created.
    pub fn new(
        engine: Engine,
        mut changes: Vec<LoggedChange>,
        end: SampleTime,
        manner: Manner,
        contents: Contents,
        mut storage: S,
    ) -> io::Result<Self> {
        let start = engine.time();
        let end = SampleTime(end.0.next_multiple_of(BLOCK as u64));
        changes.retain(|logged| logged.time < end);
        let mut midi = contents.midi.then(|| MidiFile::new(engine.transport()));
        let (engine, sounding, fades, latest) = match manner {
            Manner::AsHeard => {
                let fade = FADE.min((end - start) / 2);
                let sounding = engine.playing().clone();
                (engine, sounding, [fade, fade], end)
            }
            Manner::FinishedPiece => {
                let sounding = engine.playing().without_short_notes();
                let engine = engine.from_silence();
                (engine, sounding, [0, FADE], end + LONGEST_RING_OUT)
            }
        };
        if let Some(midi) = &mut midi {
            for timed in sounding.events(start) {
                midi.add(engine.transport(), timed.event);
            }
        }

        let rate = engine.rate();
        let [fade_in, fade_out] = fades.map(|ticks| rate.sample(SampleTime(ticks)));
        let [start, last] = [start, latest].map(|time| rate.sample(time));
        let mix = contents.mix.then_some(Source::Mix);
        let stems = engine.stems().filter(|_| contents.stems).map(Source::Stem);
        let audio = mix
            .into_iter()
            .chain(stems)
            .map(|source| {
                Ok(Part {
                    source,
                    files: WavFiles::create(source.name(), rate, &mut storage)?,
                    early: match source {
                        Source::Mix => engine.output_latency(),
                        Source::Stem(_) => engine.mix_latency(),
                    },
                    next: start,
                })
            })
            .collect::<io::Result<_>>()?;
        Ok(Self {
            engine,
            changes,
            end,
            latest,
            envelope: Envelope::new(start, fade_in, fade_out, last),
            silence: 0,
            audio,
            midi,
            storage,
        })
    }

    /// Time of the first sample of the next block.
    #[must_use]
    pub const fn time(&self) -> SampleTime {
        self.engine.time()
    }

    /// Whether everything is written that belongs in the files.
    #[must_use]
    pub fn is_done(&self) -> bool {
        self.time() >= self.latest || self.silence >= SILENCE
    }

    /// Renders the next block and writes it.
    ///
    /// # Errors
    ///
    /// When a file cannot be written.
    pub fn render(&mut self) -> io::Result<()> {
        let start = self.time();
        let is_over = start >= self.end;
        if is_over {
            // How long the sound takes to fade differs a little from rate to rate, and the notes
            // are the same at all of them.
            self.finish_midi()?;
            self.engine.ring_out();
        }
        play(&mut self.engine, &self.changes);
        if is_over && self.engine.output().peak() < NEARLY_SILENT {
            self.silence += BLOCK as u64;
        } else {
            self.silence = 0;
        }

        self.write(self.engine.rate().sample(self.time()))?;
        if let Some(midi) = &mut self.midi {
            let transport = self.engine.transport();
            for timed in self.engine.events() {
                midi.add(transport.at(timed.time), timed.event);
            }
        }
        Ok(())
    }

    /// Writes the audio of the block rendered last, up to but without the sample `end`.
    fn write(&mut self, end: u64) -> io::Result<()> {
        for part in &mut self.audio {
            let StereoBlock { left, right } = part.source.block(&self.engine);
            let early = part.early.min(left.len());
            part.early -= early;
            let count = (left.len() - early).min((end - part.next) as usize);
            let sides = [left, right].map(|side| &side[early..][..count]);
            let gains = self.envelope.gains(part.next);
            part.files.write(sides, gains, &mut self.storage)?;
            part.next += count as u64;
        }
        Ok(())
    }

    /// Completes the MIDI file, unless that is done. Notes that still sound end here.
    fn finish_midi(&mut self) -> io::Result<()> {
        if let Some(midi) = self.midi.take() {
            let file = BufWriter::new(self.storage.create("notes.mid")?);
            midi.finish(self.engine.transport(), file)?;
        }
        Ok(())
    }

    /// Completes the files, which end here even if the stretch does not.
    ///
    /// # Errors
    ///
    /// When a file cannot be written.
    pub fn finish(mut self) -> io::Result<Finished<S>> {
        self.finish_midi()?;
        let end = self.time();
        // What comes after the end only pushes out the sound that is still on its way.
        self.engine.ring_out();
        let end = self.engine.rate().sample(end);
        while self.audio.iter().any(|part| part.next < end) {
            self.engine.render();
            self.write(end)?;
        }
        let mut clipped = Vec::new();
        for part in self.audio {
            clipped.extend(part.files.finish()?);
        }
        Ok(Finished {
            storage: self.storage,
            clipped,
        })
    }
}

#[cfg(test)]
mod tests {
    use soundscape_engine::{element::Element, scenes::Scene};

    use super::*;
    use crate::memory::Memory;

    #[test]
    fn piece_that_never_falls_silent_ends_after_three_minutes() {
        // Without any element this is quicker to render.
        let mut controls = Scene::Everyday.controls();
        let off = controls.levels[Element::Percussion];
        for (_, level) in controls.levels.iter_mut() {
            *level = off;
        }
        let engine = Engine::new(1, controls);
        let contents = Contents {
            mix: false,
            stems: false,
            midi: true,
        };
        let export = Export::new(
            engine,
            Vec::new(),
            SampleTime(SECOND),
            Manner::FinishedPiece,
            contents,
            Memory::default(),
        );
        let mut export = export.expect("a new file");
        while !export.is_done() {
            assert!(export.time().0 < 200 * SECOND, "it goes on");
            export.render().expect("a written block");
            // Every sound of the engine ends some time. This pretends that one is still heard.
            export.silence = 0;
        }
        assert_eq!(export.time(), SampleTime((1 + 180) * SECOND));
    }

    #[test]
    fn clipped_files_are_named_at_the_end() {
        let engine = Engine::new(1, Scene::Everyday.controls());
        let contents = Contents {
            mix: true,
            stems: true,
            midi: false,
        };
        let storage = Memory::default();
        let export = Export::new(
            engine,
            Vec::new(),
            SampleTime(SECOND),
            Manner::AsHeard,
            contents,
            storage,
        );
        let mut export = export.expect("new files");
        // Written directly, because no setting of the controls makes a stem this loud.
        let loud = [1.5; BLOCK];
        for part in &mut export.audio[3..5] {
            part.files
                .write([&loud, &loud], loud.into_iter(), &mut export.storage)
                .expect("a written block");
        }
        let finished = export.finish().expect("finished files");
        assert_eq!(finished.clipped, ["drone.wav", "pads.wav"]);
    }
}
