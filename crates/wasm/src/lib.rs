//! Browser bindings of the session.
//!
//! `cargo xtask wasm` turns them into a JavaScript module with TypeScript declarations.

use js_sys::Float32Array;
use serde::Serialize;
use serde_wasm_bindgen::Serializer;
use soundscape_engine::{audio::BLOCK, scenes::Scene};
use soundscape_session::{Command, Session};
use wasm_bindgen::prelude::*;

/// Turns a panic into a JavaScript exception that carries its message.
#[wasm_bindgen(start)]
fn start() {
    std::panic::set_hook(Box::new(|info| wasm_bindgen::throw_str(&info.to_string())));
}

/// Live playback of one timeline.
#[wasm_bindgen]
pub struct LiveSession {
    session: Session,
    chunk: Vec<f32>,
}

#[wasm_bindgen]
impl LiveSession {
    /// A new timeline in the default scene.
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new(seed: u32) -> Self {
        Self {
            session: Session::new(seed, Scene::Everyday),
            chunk: Vec::new(),
        }
    }

    /// Carries out a command, which takes effect in the next block. Throws the reason if the
    /// command is invalid; nothing changes then.
    ///
    /// # Errors
    ///
    /// When the command is invalid.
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
            *left = block.left;
            *right = block.right;
        }
        chunk.copy_from(&self.chunk);
        Ok(())
    }

    /// Hands over everything that happened since the last call, in order.
    ///
    /// # Errors
    ///
    /// When a sample time is too large for a JavaScript number, after thousands of years.
    #[wasm_bindgen(js_name = takeUpdates, unchecked_return_type = "Update[]")]
    pub fn take_updates(&mut self) -> Result<JsValue, JsError> {
        let updates = self.session.take_updates();
        Ok(updates.serialize(&Serializer::json_compatible())?)
    }
}
