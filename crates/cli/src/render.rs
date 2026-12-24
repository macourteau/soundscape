use std::{
    fs::{self, File},
    io,
    path::PathBuf,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use soundscape_engine::{Engine, audio::BLOCK, scenes::Scene, time::SampleTime};
use soundscape_export::{Contents, Export, Manner, Storage};
use soundscape_session::{LoggedChange, play};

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
    // A change takes effect with the first block that starts at its time or later.
    let changes = job.changes.into_iter().map(|change| LoggedChange {
        time: SampleTime(change.at.0.next_multiple_of(BLOCK as u64)),
        change: change.set.into(),
    });
    let changes: Vec<_> = changes.collect();

    let mut watch = Watch::new(end);
    let mut engine = Engine::new(job.seed, job.scene.controls());
    // The stretch starts with the block that holds its start, as it does on the page.
    while engine.time() + BLOCK as u64 <= SampleTime(job.start.0) {
        watch.time(|| play(&mut engine, &changes));
        watch.report(engine.time());
    }

    let end = SampleTime(end.0);
    let mut export = Export::new(engine, changes, end, job.manner, job.contents, folder)?;
    while !export.is_done() {
        watch.time(|| export.render())?;
        watch.report(export.time());
    }
    let finished = export.finish()?;
    eprintln!("Rendered {}", watch.speed);
    for name in finished.clipped {
        eprintln!("{name} is distorted: it got louder than a file can hold. Lower its level");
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
