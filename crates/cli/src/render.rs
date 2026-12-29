use std::{
    fs::{self, File},
    io,
    path::PathBuf,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use soundscape_engine::{
    Composition, Engine, Player,
    audio::{BLOCK, Rate},
    scenes::Controls,
    time::SampleTime,
};
use soundscape_export::{Contents, Export, Manner, Storage, direct};
use soundscape_session::{LoggedChange, Session, play};
use soundscape_sound::Performer;

use crate::{Through, speed::Speed, time::Time};

/// How often a long render says where it is.
const REPORT_EVERY: Duration = Duration::from_secs(5);

/// What to render.
pub(crate) struct Job {
    pub(crate) seed: u32,
    /// At the start of the timeline.
    pub(crate) controls: Controls,
    /// The stretch of the timeline.
    pub(crate) start: Time,
    pub(crate) end: Time,
    pub(crate) manner: Manner,
    pub(crate) contents: Contents,
    /// Of the audio files.
    pub(crate) rate: Rate,
    /// In the order they happen.
    pub(crate) changes: Vec<LoggedChange>,
    pub(crate) through: Through,
    /// Where the page seeks to the start of the stretch, if it does.
    pub(crate) seek_from: Option<Time>,
    pub(crate) folder: PathBuf,
}

/// A folder that files are written to.
struct Folder {
    path: PathBuf,
    created: Vec<PathBuf>,
}

impl Storage for Folder {
    type File = File;

    fn create(&mut self, name: &str) -> io::Result<File> {
        let path = self.path.join(name);
        let file = File::create(&path).map_err(|error| {
            io::Error::new(error.kind(), format!("{}: {error}", path.display()))
        })?;
        self.created.push(path);
        Ok(file)
    }
}

/// Renders the files and returns their paths.
pub(crate) fn render(job: Job) -> Result<Vec<PathBuf>> {
    let folder = Folder {
        path: job.folder,
        created: Vec::new(),
    };
    let path = &folder.path;
    fs::create_dir_all(path).with_context(|| format!("cannot create {}", path.display()))?;

    let mut watch = Watch::new(job.end);
    let end = SampleTime(job.end.0);
    let (manner, contents) = (job.manner, job.contents);
    if let Through::Graph = job.through {
        let direct = |music: &mut Composition| direct(&job.changes, end, music);
        let mut music = Composition::new(job.seed, job.controls);
        let beginning = music.clone();
        while music.time() + BLOCK as u64 <= SampleTime(job.start.0) {
            direct(&mut music);
            music.write();
        }
        let from = match manner {
            Manner::AsHeard => beginning,
            Manner::FinishedPiece => music.clone(),
        };
        let mut performer = if contents.stems {
            Performer::with_stems(from, job.rate, direct)
        } else {
            Performer::resume(from, job.rate, direct)
        };
        while performer.time() < music.time() {
            watch.time(|| performer.render_with(direct));
            watch.report(performer.time());
        }
        let (changes, storage) = (job.changes, folder);
        let export = Export::new(performer, music, changes, end, manner, contents, storage)?;
        return save(export, watch);
    }

    let (engine, changes) = if let Some(from) = job.seek_from {
        let mut session = Session::new(job.seed, job.controls, None, false);
        while session.time() < SampleTime(from.0) {
            watch.time(|| session.render());
            watch.report(session.time());
        }
        session.approach(SampleTime(job.start.0)).finish()
    } else {
        let mut engine = Engine::at_rate(job.seed, job.controls, job.rate);
        // The stretch starts with the block that holds its start, as it does on the page.
        while engine.time() + BLOCK as u64 <= SampleTime(job.start.0) {
            watch.time(|| play(&mut engine, &job.changes));
            watch.report(engine.time());
        }
        (engine, job.changes)
    };
    let export = Export::of_engine(engine, changes, end, manner, contents, folder)?;
    save(export, watch)
}

/// Renders the stretch and returns the paths of its files.
fn save(mut export: Export<impl Player, Folder>, mut watch: Watch) -> Result<Vec<PathBuf>> {
    while !export.is_done() {
        watch.time(|| export.render())?;
        watch.report(export.time());
    }
    let finished = export.finish()?;
    eprintln!("Rendered {}", watch.speed);
    for name in finished.clipped {
        eprintln!("{name} is distorted: it got louder than a file can hold. Lower its level");
    }
    for fault in finished.faults {
        eprintln!("Something is missing in the sound: {fault}");
    }
    Ok(finished.storage.created)
}

/// Measures a render and says from time to time where it is.
struct Watch {
    speed: Speed,
    reported: Instant,
    end: Time,
}

impl Watch {
    fn new(end: Time) -> Self {
        Self {
            speed: Speed::default(),
            reported: Instant::now(),
            end,
        }
    }

    /// Measures the rendering of one block.
    fn time<T>(&mut self, render: impl FnOnce() -> T) -> T {
        let start = Instant::now();
        let result = render();
        self.speed.add(start.elapsed());
        result
    }

    fn report(&mut self, time: SampleTime) {
        if self.reported.elapsed() < REPORT_EVERY {
            return;
        }
        self.reported = Instant::now();
        eprintln!("{}", self.progress(Time(time.0)));
    }

    fn progress(&self, time: Time) -> String {
        let end = self.end;
        if time < end {
            format!("At {time} of {end}, {}", self.speed)
        } else {
            format!("At {time}, ringing out after {end}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_tells_the_stretch_from_what_rings_out_after_it() {
        let second = |number: u64| Time(number * 48_000);
        let mut watch = Watch::new(second(60));
        watch.speed.add(Duration::from_millis(1));
        let during = watch.progress(second(59));
        assert!(during.starts_with("At 0:59 of 1:00, "), "{during}");
        let after = watch.progress(second(60));
        assert_eq!(after, "At 1:00, ringing out after 1:00");
    }
}
