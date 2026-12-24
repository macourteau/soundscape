//! The licenses of the crates in the browser build, for the file that is published with the page.

use std::{
    collections::BTreeSet,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde_json::Value;

use crate::cargo;

/// The crate that the browser loads. What it depends on is published with it.
const ROOT: &str = "soundscape-wasm";

/// Lists the crates with the texts that their licenses ask to pass on.
///
/// A crate that offers the Apache License is used under it, so one copy of that text serves
/// them all. The others bring their own.
pub(crate) fn of_browser_build(root: &Path) -> Result<String> {
    let mut apache = vec!["the Rust standard library".to_owned()];
    let mut unlicensed = Vec::new();
    let mut others = String::new();
    for package in shipped(root)? {
        let title = format!("{} {}", text(&package["name"])?, text(&package["version"])?);
        let license = package["license"].as_str().unwrap_or_default();
        let files = license_files(&package)?;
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

/// Every package from elsewhere that [`ROOT`] is built from, in order of name.
fn shipped(root: &Path) -> Result<Vec<Value>> {
    let output = cargo(root)
        .args(["metadata", "--locked", "--format-version", "1"])
        .args(["--filter-platform", "wasm32-unknown-unknown"])
        .output()
        .context("cannot run cargo")?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let packages = list(&metadata["packages"])?;
    let nodes = list(&metadata["resolve"]["nodes"])?;
    let package = |id: &Value| packages.iter().find(|package| package["id"] == *id);

    let first = packages.iter().find(|package| package["name"] == ROOT);
    let mut open = vec![&first.context("the browser crate is missing")?["id"]];
    let mut seen = BTreeSet::new();
    let mut shipped = Vec::new();
    while let Some(id) = open.pop() {
        if !seen.insert(text(id)?) {
            continue;
        }
        let package = package(id).context("a dependency is missing")?;
        // These run in the compiler.
        if list(&package["targets"])?
            .iter()
            .any(|target| target["kind"][0] == "proc-macro")
        {
            continue;
        }
        if !package["source"].is_null() {
            shipped.push(package.clone());
        }
        let node = nodes.iter().find(|node| node["id"] == *id);
        for dependency in list(&node.context("a dependency is missing")?["deps"])? {
            let kinds = list(&dependency["dep_kinds"])?;
            if kinds.iter().any(|kind| kind["kind"].is_null()) {
                open.push(&dependency["pkg"]);
            }
        }
    }
    shipped.sort_by_key(|package| package["name"].to_string());
    Ok(shipped)
}

/// The files beside a package's manifest that hold licenses and notices.
fn license_files(package: &Value) -> Result<Vec<PathBuf>> {
    let manifest = Path::new(text(&package["manifest_path"])?);
    let folder = manifest.parent().context("a manifest has no folder")?;
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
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

fn text(value: &Value) -> Result<&str> {
    value.as_str().context("cargo metadata lacks a text")
}

fn list(value: &Value) -> Result<&Vec<Value>> {
    value.as_array().context("cargo metadata lacks a list")
}
