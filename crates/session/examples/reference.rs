//! Plays a scripted session natively, for comparison with the browser build.
//!
//! Reads the script as JSON from standard input, writes the updates as JSON to standard output,
//! and the samples as little-endian 32-bit floats, left and right alternating, to the file named by
//! the first argument.

use std::{
    env,
    error::Error,
    fs::File,
    io::{BufWriter, Write, stdin, stdout},
};

use serde::Deserialize;
use soundscape_engine::scenes::Scene;
use soundscape_session::{Command, Session, Work};

/// A session to play.
#[derive(Deserialize)]
struct Script {
    seed: u32,
    /// Blocks to render.
    blocks: usize,
    /// Commands, each with the block it comes before.
    commands: Vec<(usize, Command)>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let script: Script = serde_json::from_reader(stdin())?;
    let path = env::args_os().nth(1).ok_or("name the audio file")?;
    let mut audio = BufWriter::new(File::create(path)?);

    let scene = Scene::Everyday;
    let name = Some(scene.name().to_owned());
    let mut session = Session::new(script.seed, scene.controls(), name, false);
    for block in 0..script.blocks {
        for (_, command) in script.commands.iter().filter(|(at, _)| *at == block) {
            session.execute(command.clone())?;
        }
        while session.work() != Work::Done {}
        let output = session.render();
        for (left, right) in output.left.iter().zip(&output.right) {
            audio.write_all(&left.to_le_bytes())?;
            audio.write_all(&right.to_le_bytes())?;
        }
    }
    audio.flush()?;
    serde_json::to_writer(stdout(), &session.take_updates())?;
    Ok(())
}
