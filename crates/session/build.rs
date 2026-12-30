//! Names the version of the engine: a digest of the sources that make the music and its sound, and of
//! the version of Tonemill in the lock file.
//!
//! The browser and the command line are built from the same sources, but into different files, so
//! nothing in the result could tell them that they hold the same engine.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

fn main() -> io::Result<()> {
    let mut files = Vec::new();
    for package in ["../engine", "../sound"].map(Path::new) {
        let (manifest, sources) = (package.join("Cargo.toml"), package.join("src"));
        add_files(&sources, &mut files)?;
        println!("cargo::rerun-if-changed={}", manifest.display());
        println!("cargo::rerun-if-changed={}", sources.display());
        files.push(manifest);
    }
    files.sort();

    let mut digest = Digest::START;
    for file in files {
        digest.add(&file.to_string_lossy().replace('\\', "/"));
        // Line by line, because Git can change how lines end.
        fs::read_to_string(&file)?
            .lines()
            .for_each(|line| digest.add(line));
    }
    let lock = "../../Cargo.lock";
    println!("cargo::rerun-if-changed={lock}");
    let lock = fs::read_to_string(lock)?.replace('\r', "");
    let packages = lock.split("\n\n");
    let tonemill: Vec<_> = packages.filter(|text| is_tonemill(text)).collect();
    assert!(!tonemill.is_empty(), "the lock file has no Tonemill");
    for package in tonemill {
        digest.add(package.trim());
    }
    println!("cargo::rustc-env=ENGINE_VERSION={:016x}", digest.0);
    Ok(())
}

/// Whether this part of the lock file is about one of Tonemill's packages.
fn is_tonemill(package: &str) -> bool {
    let mut lines = package.lines();
    lines.any(|line| line.starts_with("name = \"tonemill"))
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
