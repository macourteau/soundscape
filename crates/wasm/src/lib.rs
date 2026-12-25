//! Browser bindings of the session.
//!
//! `cargo xtask wasm` turns them into a JavaScript module with TypeScript declarations.

mod files;

use js_sys::{Float32Array, Uint8Array};
use serde::Serialize;
use serde_wasm_bindgen::Serializer;
use soundscape_engine::{
    Snapshot,
    audio::BLOCK,
    scenes::{ControlChange, Scene},
};
use soundscape_session::{Command, Save, Session, SnapshotId};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console)]
    fn warn(message: &str);
}

/// Turns a panic into a JavaScript exception that carries its message.
#[wasm_bindgen(start)]
fn start() {
    std::panic::set_hook(Box::new(|info| wasm_bindgen::throw_str(&info.to_string())));
}

/// Live playback, with its history.
#[wasm_bindgen]
pub struct LiveSession {
    session: Session,
    saves: std::vec::IntoIter<Save>,
    chunk: Vec<f32>,
}

#[wasm_bindgen]
impl LiveSession {
    /// A new timeline in the default scene with these settings. They may come from another build:
    /// those that this one does not know are left out. `saving` says whether saves are written, and
    /// `scene` which scene the settings belong to. Without settings, that is the default scene.
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new(
        seed: u32,
        #[wasm_bindgen(unchecked_param_type = "ControlChange[]")] settings: Vec<JsValue>,
        saving: bool,
        scene: Option<String>,
    ) -> Self {
        let default = Scene::Everyday;
        let scene = scene.or_else(|| settings.is_empty().then(|| default.name().to_owned()));
        let mut controls = default.controls();
        for setting in settings {
            let change = serde_wasm_bindgen::from_value::<ControlChange>(setting);
            let applied = change
                .map_err(|error| error.to_string())
                .and_then(|change| controls.apply(change).map_err(|error| error.to_string()));
            if let Err(reason) = applied {
                warn(&format!("A saved setting is left out: {reason}"));
            }
        }
        Self::with(Session::new(seed, controls, scene, saving))
    }

    /// Continues a timeline from the last [`SaveRecord`] that this very build wrote.
    ///
    /// # Errors
    ///
    /// When the record is damaged.
    pub fn open(history: &[u8], position: Vec<u8>) -> Result<Self, JsError> {
        let session = Session::open(history, &Snapshot::from_bytes(position))?;
        Ok(Self::with(session))
    }

    fn with(session: Session) -> Self {
        Self {
            session,
            saves: Vec::new().into_iter(),
            chunk: Vec::new(),
        }
    }

    /// Carries out a command. Throws the reason if it is refused; nothing changes then.
    ///
    /// # Errors
    ///
    /// When the command is refused.
    pub fn execute(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "Command")] command: JsValue,
    ) -> Result<(), JsError> {
        let command: Command = serde_wasm_bindgen::from_value(command)?;
        Ok(self.session.execute(command)?)
    }

    /// Fills a chunk with the next audio: all samples of the left channel, then all of the right.
    ///
    /// # Errors
    ///
    /// When the chunk does not hold a whole number of blocks.
    pub fn render(&mut self, chunk: &Float32Array) -> Result<(), JsError> {
        let length = chunk.length() as usize;
        if !length.is_multiple_of(2 * BLOCK) {
            return Err(JsError::new("a chunk must hold a whole number of blocks"));
        }
        self.chunk.resize(length, 0.0);
        let (left, right) = self.chunk.split_at_mut(length / 2);
        let blocks = left.as_chunks_mut::<BLOCK>().0.iter_mut();
        for (left, right) in blocks.zip(right.as_chunks_mut::<BLOCK>().0) {
            let block = self.session.render();
            left.copy_from_slice(&block.left);
            right.copy_from_slice(&block.right);
        }
        chunk.copy_from(&self.chunk);
        Ok(())
    }

    /// Does a small part of what can wait.
    ///
    /// # Errors
    ///
    /// Never: the result can always be converted.
    #[wasm_bindgen(unchecked_return_type = "Work")]
    pub fn work(&mut self) -> Result<JsValue, JsError> {
        to_js(&self.session.work())
    }

    /// Whether `work` has something to do.
    #[wasm_bindgen(js_name = hasWork)]
    #[must_use]
    pub fn has_work(&self) -> bool {
        self.session.has_work()
    }

    /// Hands over a snapshot that `work` asked for, or nothing if it cannot be read.
    pub fn supply(&mut self, id: u32, snapshot: Option<Vec<u8>>) {
        let snapshot = snapshot.map(Snapshot::from_bytes);
        self.session.supply(SnapshotId(id), snapshot.as_ref());
    }

    /// Tells the session that nothing more can be written to storage or read from it.
    #[wasm_bindgen(js_name = stopSaving)]
    pub fn stop_saving(&mut self) {
        self.session.stop_saving();
    }

    /// Hands over everything that happened since the last call, in order.
    ///
    /// # Errors
    ///
    /// When a sample time is too large for a JavaScript number, after thousands of years.
    #[wasm_bindgen(js_name = takeUpdates, unchecked_return_type = "Update[]")]
    pub fn take_updates(&mut self) -> Result<JsValue, JsError> {
        to_js(&self.session.take_updates())
    }

    /// Hands over the next thing to write to storage, if any.
    ///
    /// # Errors
    ///
    /// Never: the settings can always be converted.
    #[wasm_bindgen(js_name = takeSave)]
    pub fn take_save(&mut self) -> Result<Option<SaveRecord>, JsError> {
        if self.saves.len() == 0 {
            self.saves = self.session.take_saves().into_iter();
        }
        let Some(save) = self.saves.next() else {
            return Ok(None);
        };
        let snapshot = save.snapshot.as_ref();
        Ok(Some(SaveRecord {
            history: Uint8Array::from(&save.history[..]),
            position: save.position.0,
            snapshot: snapshot.map(|snapshot| Uint8Array::from(snapshot.as_bytes())),
            removed: save.removed.into_iter().map(|id| id.0).collect(),
            settings: to_js(&save.settings)?,
            scene: save.scene,
        }))
    }
}

/// What to write to storage in one transaction.
#[wasm_bindgen(getter_with_clone, inspectable)]
pub struct SaveRecord {
    /// The history, without its snapshots.
    #[wasm_bindgen(readonly)]
    pub history: Uint8Array,
    /// Names the snapshot that playback continues from.
    #[wasm_bindgen(readonly)]
    pub position: u32,
    /// That snapshot, unless it is in storage already.
    #[wasm_bindgen(readonly)]
    pub snapshot: Option<Uint8Array>,
    /// Snapshots that are no longer needed.
    #[wasm_bindgen(readonly)]
    pub removed: Vec<u32>,
    /// The name of the scene, for the same purpose as the settings.
    #[wasm_bindgen(readonly)]
    pub scene: Option<String>,
    settings: JsValue,
}

#[wasm_bindgen]
impl SaveRecord {
    /// Every control, for a build that cannot read the rest.
    #[wasm_bindgen(getter, unchecked_return_type = "ControlChange[]")]
    #[must_use]
    pub fn settings(&self) -> JsValue {
        self.settings.clone()
    }
}

fn to_js(value: &impl Serialize) -> Result<JsValue, JsError> {
    Ok(value.serialize(&Serializer::json_compatible())?)
}
