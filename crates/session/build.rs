//! Names the version of the engine: a digest of its sources.
//!
//! The browser and the command line are built from the same sources, but into different files, so
//! nothing in the result could tell them that they hold the same engine.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

fn main() -> io::Result<()> {
    let engine = Path::new("../engine");
    let mut files = vec![engine.join("Cargo.toml")];
    add_files(&engine.join("src"), &mut files)?;
    files.sort();

    let mut digest = Digest::START;
    for file in files {
        digest.add(&file.to_string_lossy().replace('\\', "/"));
        // Line by line, because Git can change how lines end.
        fs::read_to_string(&file)?
            .lines()
            .for_each(|line| digest.add(line));
    }
    println!("cargo::rustc-env=ENGINE_VERSION={:016x}", digest.0);
    println!("cargo::rerun-if-changed=../engine/Cargo.toml");
    println!("cargo::rerun-if-changed=../engine/src");
    Ok(())
}

fn add_files(folder: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            add_files(&path, files)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    Ok(())
}

/// FNV-1a with 64 bits. The hasher of the standard library may differ between its versions.
struct Digest(u64);

impl Digest {
    const START: Self = Self(0xcbf2_9ce4_8422_2325);

    fn add(&mut self, text: &str) {
        for byte in text.bytes().chain(*b"\n") {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}
