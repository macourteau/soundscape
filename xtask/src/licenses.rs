//! The licenses of the libraries in what is published, for the file that goes with it.

use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Result, ensure};
use serde_json::Value;

use crate::{
    PROGRAM,
    packages::{folder, shipped, title},
};

/// The C library in the programs for Linux. It comes with Rust, so cargo does not know of it.
const MUSL: &str = include_str!("musl-COPYRIGHT");

/// The file for the page.
pub(crate) fn of_browser_build(root: &Path) -> Result<String> {
    let shipped = shipped(root, "soundscape-wasm", "wasm32-unknown-unknown")?;
    of_crates(root, &shipped.libraries)
}

/// The file for the command-line program, the same one on every platform.
pub(crate) fn of_program(root: &Path) -> Result<String> {
    let crates = of_crates(root, &shipped(root, PROGRAM, "all")?.libraries)?;
    let musl = MUSL.trim();
    Ok(format!(
        "{}\n\n# musl, in the programs for Linux\n\n{musl}\n",
        crates.trim()
    ))
}

/// Lists the crates with the texts that their licenses ask to pass on.
///
/// A crate that offers the Apache License is used under it, so one copy of that text serves
/// them all. The others bring their own.
fn of_crates(root: &Path, libraries: &[Value]) -> Result<String> {
    let mut apache = vec!["the Rust standard library".to_owned()];
    let mut unlicensed = Vec::new();
    let mut others = String::new();
    for package in libraries {
        let title = title(package)?;
        let license = package["license"].as_str().unwrap_or_default();
        let files = license_files(package)?;
        ensure!(
            !files.iter().any(|file| is_named(file, "notice")),
            "{title} has a notice, which has to be passed on too"
        );
        let mut choices = license.split(" OR ").flat_map(|part| part.split('/'));
        if choices.clone().any(|choice| choice == "Apache-2.0") {
            apache.push(title);
        } else if choices.any(|choice| choice == "Unlicense") {
            unlicensed.push(title);
        } else {
            ensure!(!files.is_empty(), "{title} ({license}) has no license file");
            write!(others, "\n## {title} ({license})\n")?;
            for file in files {
                write!(others, "\n{}\n", fs::read_to_string(file)?.trim())?;
            }
        }
    }

    let mut all = String::from("\n# Rust crates\n");
    writeln!(all, "\nIn the public domain: {}.", unlicensed.join(", "))?;
    all += &others;
    write!(all, "\n## Apache-2.0\n\nUsed by {}.\n", apache.join(", "))?;
    let apache_text = fs::read_to_string(root.join("LICENSE-APACHE"))?;
    write!(all, "\n{}\n", apache_text.trim())?;
    Ok(all)
}

/// The files beside a package's manifest that hold licenses and notices.
fn license_files(package: &Value) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder(package)?)? {
        let path = entry?.path();
        let names = ["license", "licence", "copying", "notice"];
        if path.is_file() && names.iter().any(|name| is_named(&path, name)) {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn is_named(file: &Path, start: &str) -> bool {
    file.file_name()
        .is_some_and(|name| name.to_string_lossy().to_lowercase().starts_with(start))
}
