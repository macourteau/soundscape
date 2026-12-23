use std::{
    fs::{self, File},
    io,
    path::PathBuf,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use soundscape_engine::{Engine, scenes::Scene, time::SampleTime};
use soundscape_export::{Contents, Export, Manner, Storage};

use crate::{changes::TimedChange, speed::Speed, time::Time};

/// How often a long render says where it is.
const REPORT_EVERY: Duration = Duration::from_secs(5);

/// What to render.
pub(crate) struct Job {
    pub(crate) scene: Scene,
    pub(crate) seed: u32,
    pub(crate) start: Time,
    pub(crate) length: Time,
    pub(crate) manner: Manner,
    pub(crate) contents: Contents,
    /// In the order they happen.
    pub(crate) changes: Vec<TimedChange>,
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

    let end = Time(job.start.0 + job.length.0);
    for late in job.changes.iter().filter(|change| change.at >= end) {
        eprintln!(
            "The change at {} has no effect: the stretch ends at {end}",
            late.at
        );
    }
    let mut changes = job.changes.into_iter().peekable();
    let mut due = |time: SampleTime| changes.next_if(|change| change.at.0 <= time.0);

    let mut watch = Watch::new(end);
    let mut engine = Engine::new(job.seed, job.scene.controls());
    loop {
        while let Some(change) = due(engine.time()) {
            engine.apply(change.set)?;
        }
        if engine.time().0 >= job.start.0 {
            break;
        }
        watch.time(|| {
            engine.render();
        });
        watch.report(engine.time());
    }

    let mut export = Export::new(engine, job.length.0, job.manner, job.contents, folder)?;
    while !export.is_done() {
        while let Some(change) = due(export.time()) {
            export.apply(change.set)?;
        }
        watch.time(|| export.render())?;
        watch.report(export.time());
    }
    let folder = export.finish()?;
    eprintln!("Rendered {}", watch.speed);
    Ok(folder.created)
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
        let (time, end) = (Time(time.0), self.end);
        if time < end {
            eprintln!("At {time} of {end}, {}", self.speed);
        } else {
            eprintln!("At {time}, ringing out after {end}");
        }
    }
}
