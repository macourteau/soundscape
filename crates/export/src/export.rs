use std::{
    array,
    collections::VecDeque,
    io::{self, BufWriter},
};

use soundscape_engine::{
    Engine,
    audio::{BLOCK, SAMPLE_RATE, StereoBlock},
    mixer::BusId,
    scenes::{ControlChange, ControlError},
    time::SampleTime,
};

use crate::{midi::MidiFile, storage::Storage, wav::WavFiles, words};

const SECOND: u64 = SAMPLE_RATE as u64;

/// Length of the fades of a stretch that began or ended in the middle of the music.
const FADE: u64 = 2 * SECOND;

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

/// Which files to write. All of them start and end together.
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
/// Call [`render`](Self::render) until [`is_done`](Self::is_done), applying the control changes
/// that belong to the stretch as their time comes, then [`finish`](Self::finish).
pub struct Export<S: Storage> {
    engine: Engine,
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
    /// The length is in samples and is rounded up to a whole block.
    ///
    /// # Errors
    ///
    /// When a file cannot be created.
    pub fn new(
        engine: Engine,
        length: u64,
        manner: Manner,
        contents: Contents,
        mut storage: S,
    ) -> io::Result<Self> {
        let start = engine.time();
        let end = start + length.next_multiple_of(BLOCK as u64);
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
                    files: WavFiles::create(source.name(), &mut storage)?,
                    waiting: vec![StereoBlock::SILENCE; ahead / BLOCK].into(),
                })
            })
            .collect::<io::Result<_>>()?;
        Ok(Self {
            engine,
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

    /// Changes one control from the next block on. Once the stretch is over, and only rings out,
    /// changes no longer belong to it and have no effect.
    ///
    /// # Errors
    ///
    /// When the change is invalid. Nothing changes then.
    pub fn apply(&mut self, change: ControlChange) -> Result<(), ControlError> {
        if self.time() < self.end {
            self.engine.apply(change)?;
        }
        Ok(())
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
            self.engine.ring_out();
        }
        self.engine.render();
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
        let gains = array::from_fn(|index| self.envelope.gain(self.written + index as u64));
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

    /// Completes the files, which end here even if the stretch does not.
    ///
    /// # Errors
    ///
    /// When a file cannot be written.
    pub fn finish(mut self) -> io::Result<Finished<S>> {
        let end = self.engine.transport();
        // What comes after the end only pushes out the sound that is still on its way.
        self.engine.ring_out();
        while self.written < end.time() {
            self.engine.render();
            self.write()?;
        }
        let mut clipped = Vec::new();
        for part in self.audio {
            clipped.extend(part.files.finish()?);
        }
        if let Some(midi) = self.midi {
            midi.finish(end, BufWriter::new(self.storage.create("notes.mid")?))?;
        }
        Ok(Finished {
            storage: self.storage,
            clipped,
        })
    }
}

/// The fades at the ends of the files.
struct Envelope {
    start: SampleTime,
    /// Samples that the fade at the start lasts, or 0 for none.
    fade_in: u64,
    fade_out: u64,
    /// When the fade at the end reaches silence, at the latest possible end of the files.
    end: SampleTime,
}

impl Envelope {
    const fn new(start: SampleTime, fade_in: u64, fade_out: u64, end: SampleTime) -> Self {
        Self {
            start,
            fade_in,
            fade_out,
            end,
        }
    }

    /// The gain of one sample.
    fn gain(&self, time: SampleTime) -> f32 {
        let last = self.end - (time + 1);
        rise(time - self.start, self.fade_in) * rise(last, self.fade_out)
    }
}

/// A smooth rise from 0 to 1 over `length` samples.
fn rise(position: u64, length: u64) -> f32 {
    if position >= length {
        return 1.0;
    }
    let share = position as f32 / length as f32;
    share * share * (3.0 - 2.0 * share)
}

#[cfg(test)]
mod tests {
    use soundscape_engine::scenes::Scene;

    use super::*;
    use crate::memory::Memory;

    #[test]
    fn clipped_files_are_named_at_the_end() {
        let engine = Engine::new(1, Scene::Everyday.controls());
        let contents = Contents {
            mix: true,
            stems: true,
            midi: false,
        };
        let storage = Memory::default();
        let export = Export::new(engine, SECOND, Manner::AsHeard, contents, storage);
        let mut export = export.expect("new files");
        // Written directly, because no setting of the controls makes a stem this loud.
        let loud = StereoBlock {
            left: [1.5; BLOCK],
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
    fn envelope_is_silent_at_both_ends_and_full_between_the_fades() {
        let envelope = Envelope::new(SampleTime(100), 10, 20, SampleTime(200));
        let gains: Vec<_> = (100..200).map(|t| envelope.gain(SampleTime(t))).collect();
        assert!(gains[0] <= 0.0 && gains[99] <= 0.0);
        assert!(gains[..=10].is_sorted());
        assert!(gains[10..80].iter().all(|&gain| gain >= 1.0));
        assert!(gains[79..].iter().rev().is_sorted());
        assert!((gains[5] - 0.5).abs() < 1e-6 && (gains[89] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn envelope_without_a_fade_starts_at_once() {
        let envelope = Envelope::new(SampleTime(100), 0, 20, SampleTime(200));
        assert!(envelope.gain(SampleTime(100)) >= 1.0);
    }
}
