//! Development tasks, run with `cargo xtask <task>`.

mod licenses;
mod packages;
mod release;

use std::{
    env, fs,
    path::Path,
    process::{Command, ExitCode},
};

use anyhow::{Context, Result, ensure};
use wasm_bindgen_cli_support::Bindgen;

const USAGE: &str = "Usage: cargo xtask <task>

Tasks:
  wasm                Build the engine for the browser into web/audio/wasm
  licenses            Print the licenses of the libraries in the command-line program
  release [--always]  Print the version that the current commit is due to be released as, if the
                      command-line program has changed since the last release, or even if it has
                      not. What changed goes to target/release-notes.md";

/// The crate of the command-line program.
const PROGRAM: &str = "soundscape-cli";

fn main() -> Result<ExitCode> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .context("xtask is not inside the workspace")?;
    let arguments: Vec<String> = env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["wasm"] => wasm(root)?,
        ["licenses"] => print!("{}", licenses::of_program(root)?),
        ["release"] => release(root, false)?,
        ["release", "--always"] => release(root, true)?,
        _ => {
            eprintln!("{USAGE}");
            return Ok(ExitCode::FAILURE);
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn release(root: &Path, always: bool) -> Result<()> {
    if let Some(release) = release::due(root, always)? {
        fs::write(root.join("target/release-notes.md"), &release.notes)?;
        // The log of a workflow obeys some lines, and these are the subjects of commits.
        eprintln!("What changed is in target/release-notes.md");
        println!("{}", release.version);
    } else {
        eprintln!("The command-line program has not changed since the last release");
    }
    Ok(())
}

/// Builds `crates/wasm` and its JavaScript module and TypeScript declarations.
///
/// The generator is a library here, not the `wasm-bindgen` command, so that its version always
/// comes from the lockfile, like that of the bindings it reads.
fn wasm(root: &Path) -> Result<()> {
    let target = root.join("target/wasm");
    // Panic messages name source files. The published file must not show where it was built.
    let home = env::home_dir().context("the home directory is unknown")?;
    let hide_home = format!("--remap-path-prefix={}=~", home.display());
    let status = cargo(root)
        .args(["build", "--release", "--package", "soundscape-wasm"])
        .args(["--target", "wasm32-unknown-unknown", "--target-dir"])
        .arg(&target)
        .arg("--config")
        .arg(format!(
            "target.wasm32-unknown-unknown.rustflags=[{hide_home:?}]"
        ))
        .status()
        .context("cannot run cargo")?;
    ensure!(status.success(), "the WebAssembly build failed");

    let output = root.join("web/audio/wasm");
    Bindgen::new()
        .input_path(target.join("wasm32-unknown-unknown/release/soundscape_wasm.wasm"))
        .web(true)?
        .typescript(true)
        .omit_default_module_path(false)
        .generate(&output)
        .context("cannot generate the JavaScript module")?;
    fs::write(
        output.join("licenses.txt"),
        licenses::of_browser_build(root)?,
    )?;
    println!("Built {}", output.display());
    Ok(())
}

/// The same `cargo` that runs this task.
fn cargo(root: &Path) -> Command {
    let mut command = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    command.current_dir(root);
    command
}
