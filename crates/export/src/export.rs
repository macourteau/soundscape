use std::{
    collections::VecDeque,
    io::{self, BufWriter},
};

use soundscape_engine::{
    Engine,
    audio::{BLOCK, SAMPLE_RATE, StereoBlock},
    mixer::BusId,
    time::SampleTime,
};
use soundscape_session::{LoggedChange, play};

use crate::{
    convert::{Converter, Rate},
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
    /// Exactly what played, with a short fade at each end. In MIDI, a note already sounding starts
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
    envelope: Envelope,
    /// Samples since the end of the stretch that were nearly silent, up to now.
    silence: u64,
    audio: Vec<Part<S>>,
    /// Up to where the audio files are written. The engine runs ahead of it, because its output is
    /// late.
    written: SampleTime,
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
    /// Blocks that wait until the finished mix has caught up. Stems come before the master.
    waiting: VecDeque<StereoBlock>,
}

impl<S: Storage> Export<S> {
    /// Starts an export of the stretch that begins where `engine` is.
    ///
    /// The end is rounded up to a whole block. Of the changes, those from the start of the stretch
    /// to its end apply. Later ones do not belong to it, even while it rings out.
    ///
    /// The audio files have the given rate. Nothing else depends on it.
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
        rate: Rate,
        mut storage: S,
    ) -> io::Result<Self> {
        let start = engine.time();
        let end = SampleTime(end.0.next_multiple_of(BLOCK as u64));
        changes.retain(|logged| logged.time < end);
        let mut midi = contents.midi.then(|| MidiFile::new(engine.transport()));
        let (engine, envelope) = match manner {
            Manner::AsHeard => {
                if let Some(midi) = &mut midi {
                    for event in engine.playing().events() {
                        midi.add(engine.transport(), event);
                    }
                }
                let fade = FADE.min((end - start) / 2);
                (engine, Envelope::new(start, fade, fade, end))
            }
            Manner::FinishedPiece => (
                engine.from_silence(),
                Envelope::new(start, 0, FADE, end + LONGEST_RING_OUT),
            ),
        };

        let converter = Converter::new(rate);
        let mix = contents.mix.then_some(Source::Mix);
        let stems = engine.stems().filter(|_| contents.stems).map(Source::Stem);
        let audio = mix
            .into_iter()
            .chain(stems)
            .map(|source| {
                let ahead = match source {
                    Source::Mix => 0,
                    Source::Stem(_) => engine.output_latency() - engine.mix_latency(),
                };
                Ok(Part {
                    source,
                    files: WavFiles::create(source.name(), converter.clone(), &mut storage)?,
                    waiting: vec![StereoBlock::SILENCE; ahead / BLOCK].into(),
                })
            })
            .collect::<io::Result<_>>()?;
        Ok(Self {
            engine,
            changes,
            end,
            envelope,
            silence: 0,
            audio,
            written: start,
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
        self.time() >= self.envelope.end || self.silence >= SILENCE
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
            // The notes are released here, and only their sound goes on.
            self.finish_midi()?;
            self.engine.ring_out();
        }
        play(&mut self.engine, &self.changes);
        if is_over && self.engine.output().peak() < NEARLY_SILENT {
            self.silence += BLOCK as u64;
        } else {
            self.silence = 0;
        }

        self.write()?;
        if let Some(midi) = &mut self.midi {
            let transport = self.engine.transport();
            for timed in self.engine.events() {
                midi.add(transport.at(timed.time), timed.event);
            }
        }
        Ok(())
    }

    /// Writes the audio of the block rendered last, unless it still belongs to the time before the
    /// stretch.
    fn write(&mut self) -> io::Result<()> {
        let is_early = self.time() - self.written <= self.engine.output_latency() as u64;
        let gains = self.envelope.gains(self.written);
        for part in &mut self.audio {
            part.waiting
                .push_back(part.source.block(&self.engine).clone());
            if let Some(block) = part.waiting.pop_front()
                && !is_early
            {
                part.files.write(&block, &gains, &mut self.storage)?;
            }
        }
        if !is_early {
            self.written = self.written + BLOCK as u64;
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
        while self.written < end {
            self.engine.render();
            self.write()?;
        }
        let mut clipped = Vec::new();
        for part in self.audio {
            clipped.extend(part.files.finish(&mut self.storage)?);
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
            Rate::ENGINE,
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
            Rate::ENGINE,
            storage,
        );
        let mut export = export.expect("new files");
        // Written directly, because no setting of the controls makes a stem this loud.
        let loud = StereoBlock {
            left: [1.5; BLOCK].into(),
            ..StereoBlock::SILENCE
        };
        for part in &mut export.audio[3..5] {
            part.files
                .write(&loud, &[1.0; BLOCK], &mut export.storage)
                .expect("a written block");
        }
        let finished = export.finish().expect("finished files");
        assert_eq!(finished.clipped, ["drone.wav", "pads.wav"]);
    }

    #[test]
    fn stems_add_up_at_every_rate() {
        const BLOCKS: usize = 600;
        let contents = Contents {
            mix: false,
            stems: true,
            midi: false,
        };
        for rate in [44_100, 96_000].map(Rate) {
            let mut engine = Engine::new(5, Scene::Everyday.controls());
            let export = Export::new(
                engine.clone(),
                Vec::new(),
                SampleTime(60 * SECOND),
                Manner::FinishedPiece,
                contents,
                rate,
                Memory::default(),
            );
            let mut export = export.expect("new files");
            for _ in 0..BLOCKS {
                export.render().expect("a written block");
            }
            let files = export.finish().expect("finished files").storage;

            // What the engine mixes, converted in one go.
            let mut mix = Vec::new();
            for _ in 0..engine.mix_latency() / BLOCK {
                engine.render();
            }
            for _ in 0..BLOCKS {
                engine.render();
                let block = engine.mix();
                mix.extend(block.left.iter().zip(&block.right).map(|(l, r)| [*l, *r]));
            }
            let mut converter = Converter::new(rate).expect("another rate");
            let mut expected = converter.convert(&mix);
            expected.extend(converter.finish());

            let mut sum = vec![0.0; 2 * expected.len()];
            let names = files.names();
            assert_eq!(names.len(), 12);
            for name in names {
                let file = files.file(&name);
                let reader = hound::WavReader::new(&*file).expect("a WAV file");
                assert_eq!(reader.len() as usize, sum.len(), "{name}");
                for (sum, sample) in sum.iter_mut().zip(reader.into_samples::<i32>()) {
                    *sum += sample.expect("a sample") as f32 / 8_388_608.0;
                }
            }
            let peak = expected
                .as_flattened()
                .iter()
                .fold(0.0_f32, |a, b| a.max(b.abs()));
            assert!(peak > 0.01, "nothing to compare");
            for (sum, expected) in sum.iter().zip(expected.as_flattened()) {
                assert!((sum - expected).abs() < 2e-6, "{sum} is not {expected}");
            }
        }
    }
}
