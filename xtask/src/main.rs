//! Development tasks, run with `cargo xtask <task>`.

mod licenses;

use std::{
    env, fs,
    path::Path,
    process::{Command, ExitCode},
};

use anyhow::{Context, Result, ensure};
use wasm_bindgen_cli_support::Bindgen;

const USAGE: &str = "Usage: cargo xtask <task>

Tasks:
  wasm    Build the engine for the browser into web/audio/wasm";

fn main() -> Result<ExitCode> {
    if env::args().nth(1).as_deref() != Some("wasm") {
        eprintln!("{USAGE}");
        return Ok(ExitCode::FAILURE);
    }
    wasm()?;
    Ok(ExitCode::SUCCESS)
}

/// Builds `crates/wasm` and its JavaScript module and TypeScript declarations.
///
/// The generator is a library here, not the `wasm-bindgen` command, so that its version always
/// comes from the lockfile, like that of the bindings it reads.
fn wasm() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .context("xtask is not inside the workspace")?;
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
