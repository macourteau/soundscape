use std::{
    io::{self, BufWriter},
    mem,
};

use hound::{SampleFormat, WavSpec, WavWriter};
use soundscape_engine::audio::{BLOCK, SAMPLE_RATE, StereoBlock};

use crate::storage::Storage;

const SPEC: WavSpec = WavSpec {
    channels: 2,
    sample_rate: SAMPLE_RATE,
    bits_per_sample: 24,
    sample_format: SampleFormat::Int,
};

/// One more than the largest 24-bit sample.
const FULL_SCALE: f32 = 8_388_608.0;

/// The most blocks a file can hold, about four hours: WAV counts its bytes in 32 bits. The last
/// kilobyte is left for the header.
const MOST_BLOCKS: u32 = (u32::MAX - 1024) / (BLOCK as u32 * 2 * 3);

/// A 24-bit stereo WAV file that continues in another file when it is full.
pub(crate) struct WavFiles<S: Storage> {
    name: String,
    /// Counts the files, from 1.
    part: u32,
    writer: WavWriter<BufWriter<S::File>>,
    /// Blocks written to the current file.
    blocks: u32,
    most_blocks: u32,
    /// Names of the files that hold clipped samples.
    clipped: Vec<String>,
}

impl<S: Storage> WavFiles<S> {
    /// Creates the first file, `name.wav`. Later ones are `name-2.wav` and so on.
    pub(crate) fn create(name: String, storage: &mut S) -> io::Result<Self> {
        Ok(Self {
            writer: open(&file_name(&name, 1), storage)?,
            name,
            part: 1,
            blocks: 0,
            most_blocks: MOST_BLOCKS,
            clipped: Vec::new(),
        })
    }

    /// Adds a block, with a gain for each sample. What lies beyond full scale is clipped.
    pub(crate) fn write(
        &mut self,
        block: &StereoBlock,
        gains: &[f32; BLOCK],
        storage: &mut S,
    ) -> io::Result<()> {
        if self.blocks == self.most_blocks {
            self.part += 1;
            self.blocks = 0;
            let next = open(&file_name(&self.name, self.part), storage)?;
            let full = mem::replace(&mut self.writer, next);
            full.finalize().map_err(into_io)?;
        }
        let mut clips = false;
        for ((left, right), gain) in block.left.iter().zip(&block.right).zip(gains) {
            for sample in [left, right] {
                let sample = sample * gain;
                clips |= sample.abs() > 1.0;
                let sample = (sample * FULL_SCALE).round();
                let sample = sample.clamp(-FULL_SCALE, FULL_SCALE - 1.0) as i32;
                self.writer.write_sample(sample).map_err(into_io)?;
            }
        }
        self.blocks += 1;
        if clips {
            let name = file_name(&self.name, self.part);
            if self.clipped.last() != Some(&name) {
                self.clipped.push(name);
            }
        }
        Ok(())
    }

    /// Makes the last file complete as it is, so that it can be read even if nothing more can be
    /// written.
    pub(crate) fn save(&mut self) -> io::Result<()> {
        self.writer.flush().map_err(into_io)
    }

    /// Completes the last file and returns the names of those that hold clipped samples.
    pub(crate) fn finish(self) -> io::Result<Vec<String>> {
        self.writer.finalize().map_err(into_io)?;
        Ok(self.clipped)
    }
}

/// The name of one of the files, counted from 1.
fn file_name(name: &str, part: u32) -> String {
    match part {
        1 => format!("{name}.wav"),
        _ => format!("{name}-{part}.wav"),
    }
}

fn open<S: Storage>(name: &str, storage: &mut S) -> io::Result<WavWriter<BufWriter<S::File>>> {
    let file = BufWriter::new(storage.create(name)?);
    WavWriter::new(file, SPEC).map_err(into_io)
}

fn into_io(error: hound::Error) -> io::Error {
    match error {
        hound::Error::IoError(error) => error,
        other => io::Error::other(other),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Seek, SeekFrom, Write};

    use super::*;
    use crate::memory::Memory;

    const FULL: [f32; BLOCK] = [1.0; BLOCK];

    fn constant(left: f32, right: f32) -> StereoBlock {
        StereoBlock {
            left: [left; BLOCK],
            right: [right; BLOCK],
        }
    }

    fn samples(memory: &Memory, name: &str) -> Vec<i32> {
        let file = memory.file(name);
        let reader = hound::WavReader::new(&*file).expect("a WAV file");
        assert_eq!(reader.spec(), SPEC);
        let samples = reader.into_samples();
        samples.map(|sample| sample.expect("a sample")).collect()
    }

    #[test]
    fn samples_are_scaled_and_clipped() {
        let mut memory = Memory::default();
        let mut wav = WavFiles::create("mix".into(), &mut memory).expect("a file");
        let mut gains = FULL;
        gains[1] = 0.5;
        for (left, right) in [(0.5, -0.25), (1.5, -1.5)] {
            wav.write(&constant(left, right), &gains, &mut memory)
                .expect("a written block");
        }
        assert_eq!(wav.finish().expect("a finished file"), ["mix.wav"]);
        let samples = samples(&memory, "mix.wav");
        assert_eq!(samples.len(), 4 * BLOCK);
        assert_eq!(samples[..4], [1 << 22, -(1 << 21), 1 << 21, -(1 << 20)]);
        assert_eq!(samples[2 * BLOCK..][..2], [(1 << 23) - 1, -(1 << 23)]);
    }

    #[test]
    fn full_file_continues_in_the_next_one_without_a_gap() {
        let mut memory = Memory::default();
        let mut wav = WavFiles::create("mix".into(), &mut memory).expect("a file");
        wav.most_blocks = 2;
        for index in 0..5 {
            let level = index as f32 / 8.0;
            wav.write(&constant(level, level), &FULL, &mut memory)
                .expect("a written block");
        }
        assert_eq!(wav.finish().expect("a finished file"), [""; 0]);
        let first_of_blocks = |name| -> Vec<i32> {
            let samples = samples(&memory, name).into_iter();
            samples.step_by(2 * BLOCK).map(|s| s >> 20).collect()
        };
        assert_eq!(memory.names(), ["mix-2.wav", "mix-3.wav", "mix.wav"]);
        assert_eq!(first_of_blocks("mix.wav"), [0, 1]);
        assert_eq!(first_of_blocks("mix-2.wav"), [2, 3]);
        assert_eq!(first_of_blocks("mix-3.wav"), [4]);
    }

    #[test]
    fn each_clipped_file_is_named_once() {
        let mut memory = Memory::default();
        let mut wav = WavFiles::create("bells".into(), &mut memory).expect("a file");
        wav.most_blocks = 3;
        // Exactly full scale is not too loud, and neither is a sound that the gain lowers.
        let quiet = [0.5; BLOCK];
        let blocks = [(1.0, &FULL), (1.5, &quiet), (0.0, &FULL)];
        let louder = [(0.0, &FULL), (1.01, &FULL), (-1.01, &FULL)];
        for (level, gains) in [blocks, louder, louder].concat() {
            wav.write(&constant(0.0, level), gains, &mut memory)
                .expect("a written block");
        }
        let clipped = wav.finish().expect("a finished file");
        assert_eq!(clipped, ["bells-2.wav", "bells-3.wav"]);
    }

    /// A disk without any space left.
    struct FullDisk;

    impl Storage for FullDisk {
        type File = Self;

        fn create(&mut self, _name: &str) -> io::Result<Self> {
            Ok(Self)
        }
    }

    impl Write for FullDisk {
        fn write(&mut self, _bytes: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::StorageFull.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Seek for FullDisk {
        fn seek(&mut self, _to: SeekFrom) -> io::Result<u64> {
            Ok(0)
        }
    }

    #[test]
    fn full_disk_is_reported_even_when_only_the_last_write_meets_it() {
        let mut wav = WavFiles::create("mix".into(), &mut FullDisk).expect("a file");
        let written = wav.write(&constant(0.5, 0.5), &FULL, &mut FullDisk);
        assert!(written.is_ok(), "the block fits in the buffer");
        let error = wav.finish().expect_err("no space");
        assert_eq!(error.kind(), io::ErrorKind::StorageFull);
    }

    #[test]
    fn full_file_fits_in_the_size_limit_and_holds_four_hours() {
        let bytes = u64::from(MOST_BLOCKS) * BLOCK as u64 * 2 * 3;
        assert!(u32::try_from(bytes + 1024).is_ok());
        assert!(u64::from(MOST_BLOCKS) * BLOCK as u64 > 4 * 3600 * u64::from(SAMPLE_RATE));
    }
}
