use std::{collections::VecDeque, io};

use soundscape_engine::{
    audio::{BLOCK, SAMPLE_RATE, StereoBlock},
    time::SampleTime,
};

use crate::{
    envelope::{Envelope, FADE, rise},
    storage::Storage,
    wav::WavFiles,
};

/// Blocks in the fade at the end.
const HELD_BACK: usize = FADE as usize / BLOCK;

/// How long it takes to get from the last sample before a cut to the sound after it, about 20 ms.
const JOIN: u64 = 1024;

/// Blocks between two moments from which on the file can be read if nothing more can be written.
const SAVE_EVERY: u64 = 10 * SAMPLE_RATE as u64 / BLOCK as u64;

/// A recording of what is heard, in progress.
///
/// It is written as it goes, in `recording.wav`, with a short fade at each end. If writing fails,
/// the file is still readable up to a few seconds before that.
pub struct Recording<S: Storage> {
    files: WavFiles<S>,
    storage: S,
    /// Counts from the start of the recording.
    envelope: Envelope,
    written: SampleTime,
    /// The last two seconds. They fade if the recording ends here.
    waiting: VecDeque<StereoBlock>,
    /// The last sample of each channel.
    last: [f32; 2],
    cut: Option<Cut>,
}

/// A place where the sound does not go on from what came before.
struct Cut {
    /// The last sample of each channel before it.
    before: [f32; 2],
    /// Samples since then.
    passed: u64,
}

impl<S: Storage> Recording<S> {
    /// Starts a recording.
    ///
    /// # Errors
    ///
    /// When the file cannot be created.
    pub fn new(mut storage: S) -> io::Result<Self> {
        Ok(Self {
            files: WavFiles::create("recording".into(), None, &mut storage)?,
            storage,
            envelope: Envelope::new(SampleTime(0), FADE, FADE, SampleTime(u64::MAX)),
            written: SampleTime(0),
            waiting: VecDeque::with_capacity(HELD_BACK + 1),
            last: [0.0; 2],
            cut: None,
        })
    }

    /// Adds what is heard next.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn add(&mut self, mut block: StereoBlock) -> io::Result<()> {
        if let Some(cut) = &mut self.cut {
            for (channel, before) in [&mut block.left, &mut block.right]
                .into_iter()
                .zip(cut.before)
            {
                for (sample, passed) in channel.iter_mut().zip(cut.passed..) {
                    let share = rise(passed, JOIN);
                    *sample = before + (*sample - before) * share;
                }
            }
            cut.passed += BLOCK as u64;
            self.cut.take_if(|cut| cut.passed >= JOIN);
        }
        self.last = [block.left[BLOCK - 1], block.right[BLOCK - 1]];
        self.waiting.push_back(block);
        if self.waiting.len() > HELD_BACK {
            self.write()?;
            if (self.written.0 / BLOCK as u64).is_multiple_of(SAVE_EVERY) {
                self.files.save()?;
            }
        }
        Ok(())
    }

    /// Says that the next block does not go on from the last one, because playback moved while it
    /// was paused. The recording smooths what would be a click.
    pub const fn cut(&mut self) {
        self.cut = Some(Cut {
            before: self.last,
            passed: 0,
        });
    }

    /// Writes the block that has waited longest.
    fn write(&mut self) -> io::Result<()> {
        if let Some(block) = self.waiting.pop_front() {
            let gains = self.envelope.gains(self.written);
            self.files.write(&block, &gains, &mut self.storage)?;
            self.written = self.written + BLOCK as u64;
        }
        Ok(())
    }

    /// Ends the recording and completes its files. Returns the storage that holds them.
    ///
    /// # Errors
    ///
    /// When they cannot be written.
    pub fn finish(mut self) -> io::Result<S> {
        let rest = (self.waiting.len() * BLOCK) as u64;
        self.envelope.end = self.written + rest;
        while !self.waiting.is_empty() {
            self.write()?;
        }
        self.files.finish(&mut self.storage)?;
        Ok(self.storage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::Memory;

    /// Blocks in a second.
    const SECOND: usize = SAMPLE_RATE as usize / BLOCK;

    fn constant(left: f32, right: f32) -> StereoBlock {
        StereoBlock {
            left: [left; BLOCK].into(),
            right: [right; BLOCK].into(),
        }
    }

    fn play(recording: &mut Recording<Memory>, block: &StereoBlock, blocks: usize) {
        for _ in 0..blocks {
            recording.add(block.clone()).expect("a written block");
        }
    }

    /// The samples of both channels.
    fn samples(memory: &Memory) -> [Vec<f32>; 2] {
        let file = memory.file("recording.wav");
        let reader = hound::WavReader::new(&*file).expect("a WAV file");
        let samples = reader.into_samples::<i32>();
        let samples = samples.map(|sample| sample.expect("a sample") as f32 / 8_388_608.0);
        let samples: Vec<_> = samples.collect();
        [0, 1].map(|channel| samples.iter().skip(channel).step_by(2).copied().collect())
    }

    /// The largest step from one sample to the next.
    fn steepest(samples: &[f32]) -> f32 {
        let steps = samples.windows(2).map(|pair| (pair[1] - pair[0]).abs());
        steps.fold(0.0, f32::max)
    }

    #[test]
    fn holds_all_that_was_heard_with_a_fade_at_each_end() {
        let mut recording = Recording::new(Memory::default()).expect("a file");
        play(&mut recording, &constant(0.5, -0.25), 7 * SECOND);
        let [left, right] = samples(&recording.finish().expect("a finished file"));
        assert_eq!((left.len(), right.len()), (7 * 48_000, 7 * 48_000));
        let middle = 2 * 48_000..5 * 48_000;
        assert!(left[middle.clone()].iter().all(|s| (s - 0.5).abs() < 1e-6));
        assert!(right[middle].iter().all(|s| (s + 0.25).abs() < 1e-6));
        assert!(left[..2 * 48_000].is_sorted());
        assert!(left[5 * 48_000..].iter().rev().is_sorted());
        assert!(left[0].abs() < 1e-6 && left[7 * 48_000 - 1].abs() < 1e-6);
        assert!((left[48_000] - 0.25).abs() < 1e-3 && (left[6 * 48_000] - 0.25).abs() < 1e-3);
    }

    #[test]
    fn short_recording_still_begins_and_ends_in_silence() {
        for blocks in [0, 1, SECOND, 3 * SECOND] {
            let mut recording = Recording::new(Memory::default()).expect("a file");
            play(&mut recording, &constant(0.5, 0.5), blocks);
            let [left, _] = samples(&recording.finish().expect("a finished file"));
            assert_eq!(left.len(), blocks * BLOCK);
            let ends = [left.first(), left.last()];
            assert!(ends.into_iter().flatten().all(|s| s.abs() < 1e-6));
            assert!(steepest(&left) < 0.02);
        }
    }

    #[test]
    fn cut_is_joined_without_a_click() {
        let mut recording = Recording::new(Memory::default()).expect("a file");
        play(&mut recording, &constant(0.5, 0.5), 5 * SECOND);
        recording.cut();
        play(&mut recording, &constant(-0.5, 0.25), 5 * SECOND);
        let [left, right] = samples(&recording.finish().expect("a finished file"));
        let (cut, joined) = (5 * 48_000, 5 * 48_000 + JOIN as usize);
        assert!(steepest(&left[cut - 100..joined + 100]) < 0.002);
        assert!((left[cut - 1] - 0.5).abs() < 1e-6 && (left[joined] + 0.5).abs() < 1e-6);
        assert!((right[cut - 1] - 0.5).abs() < 1e-6 && (right[joined] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn file_can_be_read_after_a_failure() {
        let memory = Memory::default();
        let mut recording = Recording::new(memory.clone()).expect("a file");
        play(&mut recording, &constant(0.5, 0.5), 25 * SECOND);
        memory.fill_up();
        let mut failed = false;
        for _ in 0..SECOND {
            failed |= recording.add(constant(0.5, 0.5)).is_err();
        }
        assert!(failed);
        drop(recording);
        let [left, _] = samples(&memory);
        assert_eq!(left.len(), 20 * 48_000);
        assert!((left[20 * 48_000 - 1] - 0.5).abs() < 1e-6);
    }
}
