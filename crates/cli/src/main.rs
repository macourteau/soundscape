//! Renders music to files from the command line.

mod changes;
mod render;
mod replay;
mod speed;
mod time;

use std::path::PathBuf;

use anyhow::{Result, ensure};
use clap::{Args, Parser, Subcommand, ValueEnum};
use soundscape_engine::{audio::Rate, scenes::Scene};
use soundscape_export::{Contents, Manner};

use crate::{render::Job, time::Time};

const CHANGES_HELP: &str = r#"Changes:
  The file given with --changes is a JSON list of what a listener does. Times count from the start
  of the timeline, amounts and levels go from 0 to 1000, and the tempo is in thousandths of a beat
  per minute:

  [
    { "at": "0:30", "set": { "tempo": 72000 } },
    { "at": "1:00", "set": { "level": { "element": "drone", "range": { "low": 0, "high": 300 } } } },
    { "at": "2:00", "scene": "everyday" },
    { "at": "2:10", "press": "cancelSceneChange" },
    { "at": "3:00", "press": "stayLikeThis" },
    { "at": "9:00", "press": "moveOn" }
  ]"#;

/// The length of a stretch if nothing else is said.
const USUAL_LENGTH: Time = Time::minutes(5);

/// The release workflow gives a program its version. Others are between two versions.
const VERSION: Option<&str> = option_env!("SOUNDSCAPE_VERSION");

/// Renders endless ambient music to files
#[derive(Parser)]
#[command(name = "soundscape", version = VERSION.unwrap_or("(not a release)"))]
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
    /// Length of the stretch [default: 5:00, or up to the end of the replay file]
    #[arg(long, value_name = "TIME")]
    length: Option<Time>,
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
    /// Samples per second in the audio files: any whole number from 8000 to 192000, or 44.1k and so
    /// on. The sound is generated at this rate, and the notes are the same at all of them. A higher
    /// one takes longer and adds only faint noise above 24 kHz, which nobody hears; one below 44100
    /// leaves out the highest sounds. Use another rate when a project or a device needs it
    #[arg(long, value_name = "HZ", default_value = "48000", value_parser = rate)]
    rate: Rate,
    /// A file with changes, described below
    #[arg(long, value_name = "FILE")]
    changes: Option<PathBuf>,
    /// A replay file that the page has saved. It holds the seed, the scene and the changes
    #[arg(long, value_name = "FILE", conflicts_with_all = ["seed", "scene", "changes"])]
    replay: Option<PathBuf>,
    /// Play up to this time as the page does, and go back from there to the start of the stretch.
    /// This is for comparing what is heard after a seek with the first time
    #[arg(long, value_name = "TIME", hide = true, conflicts_with_all = ["changes", "replay"])]
    seek_from: Option<Time>,
    /// What turns the music into sound. This is for comparing the engine with what is to replace it
    #[arg(long, value_name = "PLAYER", hide = true, value_enum, default_value_t = Through::Engine)]
    #[arg(conflicts_with = "seek_from")]
    through: Through,
    /// The folder to write to. Earlier files in it are replaced [default: SCENE-SEED, or the name
    /// of the replay file]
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

#[derive(Clone, Copy, ValueEnum)]
pub(crate) enum Through {
    Engine,
    Graph,
}

fn name(scene: Scene) -> String {
    format!("{scene:?}").to_lowercase()
}

fn scene(text: &str) -> Result<Scene, String> {
    let mut scenes = Scene::ALL.into_iter();
    let scene = scenes.find(|&scene| name(scene) == text);
    scene.ok_or_else(|| format!("the scenes are {}", Scene::ALL.map(name).join(", ")))
}

fn rate(text: &str) -> Result<Rate, String> {
    let hertz = match text.strip_suffix('k') {
        Some(thousands) => thousands.parse().ok().and_then(|thousands: f64| {
            let hertz = thousands * 1000.0;
            let is_whole = (hertz - hertz.round()).abs() < 1e-6;
            is_whole.then_some(hertz.round() as u32)
        }),
        None => text.parse().ok(),
    };
    let (lowest, highest) = (Rate::LOWEST, Rate::HIGHEST);
    hertz
        .and_then(Rate::new)
        .ok_or_else(|| format!("a rate is a whole number from {lowest} to {highest}"))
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
        ensure!(
            self.length != Some(Time(0)),
            "the length must be more than 0"
        );
        let start = self.start;
        ensure!(
            self.seek_from.is_none_or(|from| start < from),
            "a seek goes back"
        );
        ensure!(
            self.seek_from.is_none() || self.rate.is_clock(),
            "a seek works at 48000 Hz only"
        );
        let (seed, controls, changes, end, name) = if let Some(path) = &self.replay {
            let recipe = replay::read(path)?;
            let last = Time(recipe.length.0);
            ensure!(start < last, "the replay file ends at {last}");
            let wanted = self.length.map_or(last, |length| start + length);
            if wanted > last {
                eprintln!("The stretch ends at {last}, where the replay file does");
            }
            let name = path.file_stem().unwrap_or_default().into();
            let end = wanted.min(last);
            (recipe.seed, recipe.controls, recipe.changes, end, name)
        } else {
            let (seed, scene) = (self.seed, self.scene);
            let end = start + self.length.unwrap_or(USUAL_LENGTH);
            let changes = match &self.changes {
                Some(path) => changes::read(path, seed, scene, end)?,
                None => Vec::new(),
            };
            let name = format!("{}-{seed}", name(scene)).into();
            (seed, scene.controls(), changes, end, name)
        };
        Ok(Job {
            seed,
            controls,
            start,
            end,
            manner: match self.save_as {
                SaveAs::Heard => Manner::AsHeard,
                SaveAs::FinishedPiece => Manner::FinishedPiece,
            },
            contents: Contents {
                mix: self.mix || !(self.stems || self.midi),
                stems: self.stems,
                midi: self.midi,
            },
            rate: self.rate,
            changes,
            through: self.through,
            seek_from: self.seek_from,
            folder: self.out.unwrap_or(name),
        })
    }
}
