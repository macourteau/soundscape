//! Renders music to files from the command line.

mod changes;
mod render;
mod speed;
mod time;

use std::path::PathBuf;

use anyhow::{Result, ensure};
use clap::{Args, Parser, Subcommand, ValueEnum};
use soundscape_engine::scenes::Scene;
use soundscape_export::{Contents, Manner};

use crate::{render::Job, time::Time};

const CHANGES_HELP: &str = r#"Control changes:
  The file given with --changes is a JSON list. Times count from the start of the timeline, amounts
  and levels go from 0 to 1000, and the tempo is in thousandths of a beat per minute:

  [
    { "at": "0:30", "set": { "tempo": 72000 } },
    { "at": "1:00", "set": { "level": { "element": "drone", "range": { "low": 0, "high": 300 } } } }
  ]"#;

/// Renders endless ambient music to files
#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    task: Task,
}

#[derive(Subcommand)]
enum Task {
    /// Render a stretch of music to a mix, stems, MIDI or any combination
    #[command(after_help = CHANGES_HELP)]
    Render(RenderArgs),
    /// List the scenes
    Scenes,
}

#[derive(Args)]
struct RenderArgs {
    /// The scene to play
    #[arg(long, default_value = "everyday", value_parser = scene)]
    scene: Scene,
    /// The same seed always gives the same music
    #[arg(long, default_value_t = 1)]
    seed: u32,
    /// Where the stretch starts: 1:02:03, 2:03 or 3.5 (seconds)
    #[arg(long, value_name = "TIME", default_value = "0")]
    start: Time,
    /// Length of the stretch
    #[arg(long, value_name = "TIME", default_value = "5:00")]
    length: Time,
    /// How the stretch begins and ends
    #[arg(long = "as", value_name = "MANNER", value_enum, default_value_t = SaveAs::Heard)]
    save_as: SaveAs,
    /// Write the mix, in mix.wav. This is the default
    #[arg(long)]
    mix: bool,
    /// Write one audio file per element, and one each for the reverb and the echoes
    #[arg(long)]
    stems: bool,
    /// Write the notes, in notes.mid
    #[arg(long)]
    midi: bool,
    /// A file with control changes, described below
    #[arg(long, value_name = "FILE")]
    changes: Option<PathBuf>,
    /// The folder to write to. Earlier files in it are replaced [default: SCENE-SEED]
    #[arg(long, value_name = "FOLDER")]
    out: Option<PathBuf>,
}

#[derive(Clone, Copy, ValueEnum)]
enum SaveAs {
    /// Exactly what plays, with a short fade at each end
    Heard,
    /// Starts from silence, and rings out after the end
    FinishedPiece,
}

fn name(scene: Scene) -> String {
    format!("{scene:?}").to_lowercase()
}

fn scene(text: &str) -> Result<Scene, String> {
    let mut scenes = Scene::ALL.into_iter();
    let scene = scenes.find(|&scene| name(scene) == text);
    scene.ok_or_else(|| format!("the scenes are {}", Scene::ALL.map(name).join(", ")))
}

fn main() -> Result<()> {
    match Cli::parse().task {
        Task::Scenes => {
            for scene in Scene::ALL {
                println!("{}", name(scene));
            }
        }
        Task::Render(args) => {
            for path in render::render(args.job()?)? {
                println!("{}", path.display());
            }
        }
    }
    Ok(())
}

impl RenderArgs {
    fn job(self) -> Result<Job> {
        ensure!(self.length.0 > 0, "the length must be more than 0");
        let changes = match self.changes {
            Some(path) => changes::read(&path, self.scene.controls())?,
            None => Vec::new(),
        };
        let default_folder = || format!("{}-{}", name(self.scene), self.seed).into();
        Ok(Job {
            scene: self.scene,
            seed: self.seed,
            start: self.start,
            length: self.length,
            manner: match self.save_as {
                SaveAs::Heard => Manner::AsHeard,
                SaveAs::FinishedPiece => Manner::FinishedPiece,
            },
            contents: Contents {
                mix: self.mix || !(self.stems || self.midi),
                stems: self.stems,
                midi: self.midi,
            },
            changes,
            folder: self.out.unwrap_or_else(default_folder),
        })
    }
}
