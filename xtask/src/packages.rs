//! The packages that a crate of the workspace is built from.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, ensure};
use serde_json::Value;

use crate::cargo;

/// What a program or a browser build contains.
pub(crate) struct Shipped {
    /// The packages from elsewhere, in order of name.
    pub(crate) libraries: Vec<Value>,
    /// The folders of the packages of the workspace, that of the crate itself included.
    pub(crate) own: Vec<PathBuf>,
}

/// The crate `name` of the workspace at `root` with all it depends on, for one platform or for
/// `all` of them. What only runs in the compiler is left out.
pub(crate) fn shipped(root: &Path, name: &str, platform: &str) -> Result<Shipped> {
    // Only this knows which optional dependencies the crate has when it is built on its own.
    let tree = output(
        cargo(root)
            .args(["tree", "--locked", "--package", name, "--target", platform])
            .args(["--edges", "normal,no-proc-macro"])
            .args(["--prefix", "none", "--format", "{p}"]),
    )?;
    // A line is `name v1.2.3`, and can go on.
    let titles = tree.lines().filter_map(|line| line.split_once(" v"));
    let titles: BTreeSet<_> = titles
        .map(|(name, rest)| format!("{name} {}", rest.split(' ').next().unwrap_or(rest)))
        .collect();

    let metadata = output(cargo(root).args(["metadata", "--locked", "--format-version", "1"]))?;
    let metadata: Value = serde_json::from_str(&metadata)?;
    let packages = metadata["packages"].as_array();
    let mut shipped = Shipped {
        libraries: Vec::new(),
        own: Vec::new(),
    };
    for package in packages.context("cargo metadata lists no packages")? {
        if !titles.contains(&title(package)?) {
            continue;
        }
        if package["source"].is_null() {
            shipped.own.push(folder(package)?.to_owned());
        } else {
            shipped.libraries.push(package.clone());
        }
    }
    let found = shipped.libraries.len() + shipped.own.len();
    ensure!(found == titles.len(), "cargo metadata lacks a package");
    shipped
        .libraries
        .sort_by_key(|package| package["name"].to_string());
    Ok(shipped)
}

/// What a command prints. It must succeed.
pub(crate) fn output(command: &mut Command) -> Result<String> {
    let output = command
        .output()
        .with_context(|| format!("cannot run {command:?}"))?;
    ensure!(
        output.status.success(),
        "{command:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?)
}

/// The name and version of a package.
pub(crate) fn title(package: &Value) -> Result<String> {
    let (name, version) = (text(&package["name"])?, text(&package["version"])?);
    Ok(format!("{name} {version}"))
}

/// The folder that holds a package's manifest.
pub(crate) fn folder(package: &Value) -> Result<&Path> {
    let manifest = Path::new(text(&package["manifest_path"])?);
    manifest.parent().context("a manifest has no folder")
}

fn text(value: &Value) -> Result<&str> {
    value.as_str().context("cargo metadata lacks a text")
}
