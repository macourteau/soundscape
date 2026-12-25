//! Exports and recordings, written to the browser's files.

use std::{
    io::{self, Seek, SeekFrom, Write},
    mem,
};

use js_sys::Float32Array;
use soundscape_engine::{
    Snapshot,
    audio::{BLOCK, StereoBlock},
    time::SampleTime,
};
use soundscape_export::{Contents, Export, Manner, Rate, Recording, Storage};
use soundscape_session::{Approach, SnapshotId, Step, Work};
use wasm_bindgen::prelude::*;

use crate::{LiveSession, to_js};

#[wasm_bindgen(typescript_custom_section)]
const FOLDER: &str = "
/** Where an export or a recording puts its files. */
export interface Folder {
    /** Creates an empty file. */
    create(name: string): OpenFile;
}

/** A file being written. */
export interface OpenFile {
    /** Writes these bytes at a place in the file. Returns how many of them it took. */
    write(bytes: Uint8Array, at: number): number;
}
";

#[wasm_bindgen]
extern "C" {
    /// Where an export or a recording puts its files.
    #[wasm_bindgen(typescript_type = "Folder")]
    pub type Folder;

    #[wasm_bindgen(method, catch)]
    fn create(this: &Folder, name: &str) -> Result<OpenFile, JsValue>;

    /// A file being written.
    pub type OpenFile;

    #[wasm_bindgen(method, catch)]
    fn write(this: &OpenFile, bytes: &[u8], at: f64) -> Result<u32, JsValue>;
}

/// What the browser says about a failure.
fn into_io(error: JsValue) -> io::Error {
    let message = match error.dyn_into::<js_sys::Error>() {
        Ok(error) => error.message().into(),
        Err(other) => format!("{other:?}"),
    };
    io::Error::other(message)
}

impl Storage for Folder {
    type File = BrowserFile;

    fn create(&mut self, name: &str) -> io::Result<BrowserFile> {
        let file = Self::create(self, name).map_err(into_io)?;
        Ok(BrowserFile {
            file,
            position: 0,
            length: 0,
        })
    }
}

/// An open file and the place where the next bytes go.
pub struct BrowserFile {
    file: OpenFile,
    position: u64,
    length: u64,
}

impl Write for BrowserFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.file.write(bytes, self.position as f64);
        let written = written.map_err(into_io)?;
        self.position += u64::from(written);
        self.length = self.length.max(self.position);
        Ok(written as usize)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for BrowserFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let position = match to {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::Current(distance) => self.position.checked_add_signed(distance),
            SeekFrom::End(distance) => self.length.checked_add_signed(distance),
        };
        self.position = position.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.position)
    }
}

/// What an export writes.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum SaveFormat {
    /// The sound.
    Audio = "audio",
    /// The notes.
    Midi = "midi",
}

/// How an export begins and ends, as [`Manner`] says.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum SaveManner {
    /// With what sounds there.
    AsHeard = "asHeard",
    /// With silence.
    FinishedPiece = "finishedPiece",
}

/// An export of a part of the timeline, which goes on while playback does.
#[wasm_bindgen]
pub struct StretchExport {
    stage: Stage,
    start: SampleTime,
    end: SampleTime,
    manner: Manner,
    contents: Contents,
}

enum Stage {
    /// On the way to the start of the stretch.
    Approaching(Approach, Folder),
    Rendering(Box<Export<Folder>>),
    Over,
}

#[wasm_bindgen]
impl LiveSession {
    /// Starts an export of a stretch of the timeline as shown, in samples: its notes in
    /// `notes.mid` or its sound in `mix.wav`.
    ///
    /// # Errors
    ///
    /// When nothing was played in that stretch.
    #[wasm_bindgen(js_name = exportStretch)]
    pub fn export_stretch(
        &self,
        from: f64,
        to: f64,
        format: SaveFormat,
        manner: SaveManner,
        folder: Folder,
    ) -> Result<StretchExport, JsError> {
        let approach = self.session.approach(SampleTime(from as u64));
        let start = approach.target();
        let end = SampleTime(to as u64).min(self.session.recorded_end());
        if end <= start {
            return Err(JsError::new("nothing was played there"));
        }
        let is_midi = matches!(format, SaveFormat::Midi);
        Ok(StretchExport {
            stage: Stage::Approaching(approach, folder),
            start,
            end,
            manner: match manner {
                SaveManner::FinishedPiece => Manner::FinishedPiece,
                _ => Manner::AsHeard,
            },
            contents: Contents {
                mix: !is_midi,
                stems: false,
                midi: is_midi,
            },
        })
    }
}

#[wasm_bindgen]
impl LiveSession {
    /// The recipe of the whole timeline as shown, for a replay file.
    ///
    /// # Errors
    ///
    /// When the timeline is too long for a JavaScript number, after thousands of years.
    #[wasm_bindgen(unchecked_return_type = "Replay")]
    pub fn replay(&self) -> Result<JsValue, JsError> {
        to_js(&self.session.replay())
    }

    /// The same recipe with the changes that wait to be played. The host keeps it for the case that
    /// the engine fails, because nothing can be asked of the engine after that.
    ///
    /// # Errors
    ///
    /// When the timeline is too long for a JavaScript number, after thousands of years.
    #[wasm_bindgen(js_name = replayAhead, unchecked_return_type = "Replay")]
    pub fn replay_ahead(&self) -> Result<JsValue, JsError> {
        to_js(&self.session.replay_ahead())
    }

    /// The moment that the next chunk starts at, in samples.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn time(&self) -> f64 {
        self.session.time().0 as f64
    }
}

#[wasm_bindgen]
impl StretchExport {
    /// Does a small part of the work. `load` asks for a snapshot, to be handed to `supply` before
    /// the next call. After `done`, the file is complete.
    ///
    /// # Errors
    ///
    /// When the start of the stretch is out of reach or the file cannot be written.
    #[wasm_bindgen(unchecked_return_type = "Work")]
    pub fn work(&mut self, session: &LiveSession) -> Result<JsValue, JsError> {
        to_js(&self.step(session)?)
    }

    fn step(&mut self, session: &LiveSession) -> Result<Work, JsError> {
        // After a failure, there is nothing left to do.
        match mem::replace(&mut self.stage, Stage::Over) {
            Stage::Approaching(mut approach, folder) => {
                let work = match session.session.step_towards(&mut approach) {
                    Step::More | Step::Waiting => Work::More,
                    Step::Load(id) => Work::Load(id),
                    Step::Lost => return Err(JsError::new("this moment is out of reach")),
                    Step::Arrived => {
                        let (engine, changes) = approach.finish().expect("it has arrived");
                        let (end, manner, contents) = (self.end, self.manner, self.contents);
                        let rate = Rate::ENGINE;
                        let export =
                            Export::new(engine, changes, end, manner, contents, rate, folder)?;
                        self.stage = Stage::Rendering(Box::new(export));
                        return Ok(Work::More);
                    }
                };
                self.stage = Stage::Approaching(approach, folder);
                Ok(work)
            }
            Stage::Rendering(mut export) if !export.is_done() => {
                export.render()?;
                self.stage = Stage::Rendering(export);
                Ok(Work::More)
            }
            Stage::Rendering(export) => {
                export.finish()?;
                Ok(Work::Done)
            }
            Stage::Over => Ok(Work::Done),
        }
    }

    /// Hands over a snapshot that `work` asked for, or nothing if it cannot be read.
    pub fn supply(&mut self, id: u32, snapshot: Option<Vec<u8>>) {
        if let Stage::Approaching(approach, _) = &mut self.stage {
            let snapshot = snapshot.map(Snapshot::from_bytes);
            approach.supply(SnapshotId(id), snapshot.as_ref());
        }
    }

    /// How much of the stretch is written, in percent. It stays at 100 while the end rings out.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn percent(&self) -> u32 {
        match &self.stage {
            Stage::Approaching(..) => 0,
            Stage::Rendering(export) => {
                let done = export.time().min(self.end) - self.start;
                (done * 100 / (self.end - self.start)) as u32
            }
            Stage::Over => 100,
        }
    }
}

/// A recording of what is heard, in `recording.wav`.
#[wasm_bindgen]
pub struct LiveRecording {
    recording: Recording<Folder>,
}

#[wasm_bindgen]
impl LiveRecording {
    /// Starts a recording.
    ///
    /// # Errors
    ///
    /// When its file cannot be created.
    #[wasm_bindgen(constructor)]
    pub fn new(folder: Folder) -> Result<Self, JsError> {
        let recording = Recording::new(folder)?;
        Ok(Self { recording })
    }

    /// Adds a chunk that was heard: all samples of the left channel, then all of the right.
    ///
    /// # Errors
    ///
    /// When it cannot be written. The file can still be read up to a few seconds before that.
    pub fn add(&mut self, chunk: &Float32Array) -> Result<(), JsError> {
        let samples = chunk.to_vec();
        let (left, right) = samples.split_at(samples.len() / 2);
        let blocks = left.as_chunks::<BLOCK>().0.iter();
        for (&left, &right) in blocks.zip(right.as_chunks::<BLOCK>().0) {
            self.recording.add(StereoBlock {
                left: left.into(),
                right: right.into(),
            })?;
        }
        Ok(())
    }

    /// Says that the next chunk does not go on from the last one, because playback moved while it
    /// was paused.
    pub fn cut(&mut self) {
        self.recording.cut();
    }

    /// Completes the files.
    ///
    /// # Errors
    ///
    /// When they cannot be written.
    pub fn finish(self) -> Result<(), JsError> {
        self.recording.finish()?;
        Ok(())
    }
}
