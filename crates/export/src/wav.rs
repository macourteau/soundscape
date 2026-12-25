use std::{
    array,
    io::{self, BufWriter},
    mem,
};

use hound::{SampleFormat, WavSpec, WavWriter};
use soundscape_engine::audio::{BLOCK, StereoBlock};

use crate::{
    convert::{Converter, Rate},
    storage::Storage,
};

/// One more than the largest 24-bit sample.
const FULL_SCALE: f32 = 8_388_608.0;

/// The most samples per channel that a file can hold, about four hours at 48 kHz and one at 192:
/// WAV counts its bytes in 32 bits. The last kilobyte is left for the header.
const MOST_FRAMES: usize = (u32::MAX as usize - 1024) / (2 * 3);

/// A 24-bit stereo WAV file that continues in another file when it is full.
pub(crate) struct WavFiles<S: Storage> {
    name: String,
    /// Not there if the files have the rate of the engine.
    converter: Option<Converter>,
    /// Counts the files, from 1.
    part: u32,
    writer: WavWriter<BufWriter<S::File>>,
    /// Samples per channel in the current file.
    frames: usize,
    most_frames: usize,
    /// Names of the files that hold clipped samples.
    clipped: Vec<String>,
}

impl<S: Storage> WavFiles<S> {
    /// Creates the first file, `name.wav`. Later ones are `name-2.wav` and so on.
    pub(crate) fn create(
        name: String,
        converter: Option<Converter>,
        storage: &mut S,
    ) -> io::Result<Self> {
        Ok(Self {
            writer: open(&file_name(&name, 1), converter.as_ref(), storage)?,
            name,
            converter,
            part: 1,
            frames: 0,
            most_frames: MOST_FRAMES,
            clipped: Vec::new(),
        })
    }

    /// Adds a block, with a gain for each sample.
    pub(crate) fn write(
        &mut self,
        block: &StereoBlock,
        gains: &[f32; BLOCK],
        storage: &mut S,
    ) -> io::Result<()> {
        let frames: [_; BLOCK] = array::from_fn(|index| {
            [block.left[index], block.right[index]].map(|s| s * gains[index])
        });
        if let Some(converter) = &mut self.converter {
            let converted = converter.convert(&frames);
            self.append(&converted, storage)
        } else {
            self.append(&frames, storage)
        }
    }

    /// Adds samples at the rate of the files, all to the same file. What lies beyond full scale is
    /// clipped.
    fn append(&mut self, frames: &[[f32; 2]], storage: &mut S) -> io::Result<()> {
        if self.frames + frames.len() > self.most_frames {
            self.part += 1;
            self.frames = 0;
            let name = file_name(&self.name, self.part);
            let next = open(&name, self.converter.as_ref(), storage)?;
            let full = mem::replace(&mut self.writer, next);
            full.finalize().map_err(into_io)?;
        }
        let mut clips = false;
        for sample in frames.as_flattened() {
            clips |= sample.abs() > 1.0;
            let sample = (sample * FULL_SCALE).round();
            let sample = sample.clamp(-FULL_SCALE, FULL_SCALE - 1.0) as i32;
            self.writer.write_sample(sample).map_err(into_io)?;
        }
        self.frames += frames.len();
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
    pub(crate) fn finish(mut self, storage: &mut S) -> io::Result<Vec<String>> {
        if let Some(converter) = &mut self.converter {
            let rest = converter.finish();
            self.append(&rest, storage)?;
        }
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

fn open<S: Storage>(
    name: &str,
    converter: Option<&Converter>,
    storage: &mut S,
) -> io::Result<WavWriter<BufWriter<S::File>>> {
    let spec = WavSpec {
        channels: 2,
        sample_rate: converter.map_or(Rate::ENGINE, Converter::rate).hertz(),
        bits_per_sample: 24,
        sample_format: SampleFormat::Int,
    };
    let file = BufWriter::new(storage.create(name)?);
    WavWriter::new(file, spec).map_err(into_io)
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
            left: [left; BLOCK].into(),
            right: [right; BLOCK].into(),
        }
    }

    fn samples(memory: &Memory, name: &str) -> Vec<i32> {
        let file = memory.file(name);
        let reader = hound::WavReader::new(&*file).expect("a WAV file");
        let samples = reader.into_samples();
        samples.map(|sample| sample.expect("a sample")).collect()
    }

    #[test]
    fn samples_are_scaled_and_clipped() {
        let mut memory = Memory::default();
        let mut wav = WavFiles::create("mix".into(), None, &mut memory).expect("a file");
        let mut gains = FULL;
        gains[1] = 0.5;
        for (left, right) in [(0.5, -0.25), (1.5, -1.5)] {
            wav.write(&constant(left, right), &gains, &mut memory)
                .expect("a written block");
        }
        assert_eq!(
            wav.finish(&mut memory).expect("a finished file"),
            ["mix.wav"]
        );
        let samples = samples(&memory, "mix.wav");
        assert_eq!(samples.len(), 4 * BLOCK);
        assert_eq!(samples[..4], [1 << 22, -(1 << 21), 1 << 21, -(1 << 20)]);
        assert_eq!(samples[2 * BLOCK..][..2], [(1 << 23) - 1, -(1 << 23)]);
    }

    #[test]
    fn full_file_continues_in_the_next_one_without_a_gap() {
        let mut memory = Memory::default();
        let mut wav = WavFiles::create("mix".into(), None, &mut memory).expect("a file");
        wav.most_frames = 2 * BLOCK;
        for index in 0..5 {
            let level = index as f32 / 8.0;
            wav.write(&constant(level, level), &FULL, &mut memory)
                .expect("a written block");
        }
        assert_eq!(wav.finish(&mut memory).expect("a finished file"), [""; 0]);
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
        let mut wav = WavFiles::create("bells".into(), None, &mut memory).expect("a file");
        wav.most_frames = 3 * BLOCK;
        // Exactly full scale is not too loud, and neither is a sound that the gain lowers.
        let quiet = [0.5; BLOCK];
        let blocks = [(1.0, &FULL), (1.5, &quiet), (0.0, &FULL)];
        let louder = [(0.0, &FULL), (1.01, &FULL), (-1.01, &FULL)];
        for (level, gains) in [blocks, louder, louder].concat() {
            wav.write(&constant(0.0, level), gains, &mut memory)
                .expect("a written block");
        }
        let clipped = wav.finish(&mut memory).expect("a finished file");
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
        let mut wav = WavFiles::create("mix".into(), None, &mut FullDisk).expect("a file");
        let written = wav.write(&constant(0.5, 0.5), &FULL, &mut FullDisk);
        assert!(written.is_ok(), "the block fits in the buffer");
        let error = wav.finish(&mut FullDisk).expect_err("no space");
        assert_eq!(error.kind(), io::ErrorKind::StorageFull);
    }

    #[test]
    fn full_file_fits_in_the_size_limit_and_holds_four_hours() {
        assert!(u32::try_from(MOST_FRAMES * 2 * 3 + 1024).is_ok());
        assert_eq!(MOST_FRAMES / 48_000 / 3600, 4);
    }

    /// A loud tone whose peaks lie between the samples, which reach only 0.85.
    fn tone(blocks: usize, most_frames: usize) -> (Memory, Vec<String>) {
        let mut memory = Memory::default();
        let converter = Converter::new(Rate(96_000));
        let mut wav = WavFiles::create("mix".into(), converter, &mut memory).expect("a file");
        wav.most_frames = most_frames;
        let samples: [f32; BLOCK] = array::from_fn(|index| [0.85, 0.85, -0.85, -0.85][index % 4]);
        let block = StereoBlock {
            left: samples.into(),
            right: samples.into(),
        };
        for _ in 0..blocks {
            wav.write(&block, &FULL, &mut memory)
                .expect("a written block");
        }
        let clipped = wav.finish(&mut memory).expect("finished files");
        (memory, clipped)
    }

    #[test]
    fn converted_sound_goes_on_across_files_and_is_checked_for_clipping() {
        let (whole, clipped) = tone(5, MOST_FRAMES);
        assert_eq!(clipped, ["mix.wav"]);
        let whole = samples(&whole, "mix.wav");
        assert_eq!(whole.len(), 5 * 2 * 2 * BLOCK);

        // The last file holds only what comes after the last block.
        let (parts, _) = tone(5, 2 * 2 * BLOCK);
        let names = parts.names();
        assert!(names.len() > 2, "{names:?}");
        let mut joined = samples(&parts, "mix.wav");
        for part in 2..=names.len() as u32 {
            joined.extend(samples(&parts, &file_name("mix", part)));
        }
        assert!(joined == whole, "something is lost between two files");
    }
}
