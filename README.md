# Soundscape

A web page that generates endless ambient music to listen to while working: https://macourteau.github.io/soundscape/

An engine written in Rust synthesizes everything as it plays. It runs as WebAssembly in the browser, and natively in a command-line renderer that writes music to files.

## Requirements

- Rust, stable, with the target for WebAssembly: `rustup target add wasm32-unknown-unknown`
- Node.js 26
- ffmpeg and midicsv, which some tests use to check exported files

The command-line renderer needs only Rust.

## Command-line renderer

The [latest release](https://github.com/macourteau/soundscape/releases/latest) has the program for each system. Unpack the archive and run `soundscape`, or `soundscape.exe` on Windows. It needs nothing else.

| System                | File name ends with                 |
| --------------------- | ----------------------------------- |
| macOS, Apple silicon  | `aarch64-apple-darwin.tar.gz`       |
| macOS, Intel          | `x86_64-apple-darwin.tar.gz`        |
| Windows, Intel or AMD | `x86_64-pc-windows-msvc.zip`        |
| Windows, ARM          | `aarch64-pc-windows-msvc.zip`       |
| Linux, Intel or AMD   | `x86_64-unknown-linux-musl.tar.gz`  |
| Linux, ARM            | `aarch64-unknown-linux-musl.tar.gz` |

The programs for macOS and Windows are signed by Marc-Antoine Courteau. `SHA256SUMS` has the checksums, and `gh attestation verify FILE --repo macourteau/soundscape` tells whether a file was built from this repository.

The commands below run it from a checkout. With a downloaded program, type `soundscape` in place of `cargo run --bin soundscape --`.

```sh
cargo run --bin soundscape -- scenes
cargo run --bin soundscape -- render --scene pulse --seed 7 --length 10:00 --out out/pulse
```

The first command lists the scenes. The second writes ten minutes of Pulse to `out/pulse/mix.wav`, which git ignores. A WAV file takes about 17 MB per minute at the usual 48 kHz, and so does every stem. The same version of the engine always makes the same music from the same scene, seed and changes.

By default a render holds the first five minutes of the Everyday scene with seed 1, and goes to a folder named after the scene and the seed, such as `everyday-1`. Earlier files in the folder are replaced.

| Option | What it does |
| --- | --- |
| `--scene`, `--seed` | Choose the music |
| `--start`, `--length` | Choose the stretch, as `1:02:03`, `2:03` or seconds |
| `--as finished-piece` | Starts from silence and rings out at the end. Without it, the file holds exactly what plays, with a short fade at each end |
| `--mix`, `--stems`, `--midi` | Choose what to write: the mix (the default), one audio file per element and shared effect, or the notes. You can combine them. The mix always comes with the separate files. They add up to what it was before its compressor and master, which make it about 6 dB louder, or less while many levels are far up |
| `--rate HZ` | Samples per second in the audio files: any whole number from 8000 to 192000, 48000 by default. The sound is generated at this rate, and the notes are the same at all of them. A higher one takes longer and adds only faint noise above 24 kHz, which nobody hears; one below 44100 leaves out the highest sounds. Use another rate when a project or a device needs it |
| `--replay FILE` | Renders a replay file saved by the page |
| `--changes FILE` | Applies changes to the controls over time, from a JSON file |
| `--out FOLDER` | Where the files go |

To render again what the page played, as separate tracks and notes:

```sh
cargo run --bin soundscape -- render --replay soundscape.json --stems --midi --out out/session
```

If another version of the engine made the replay file, the renderer warns that the music may differ.

`cargo run --bin soundscape -- render --help` describes every option and the format of the file with changes.

## Web page

```sh
cd web
npm ci
npm run dev
```

This builds the engine and opens the development page. The page itself is at `/` on the same server. `npm run build` writes the page as it is published to `web/dist`.

The browser tests need their browsers once: `npx playwright install`.

## Where things are

- `crates/engine`: composes the music, and holds the instruments
- `crates/sound`: plays the music through a graph of nodes of the audio engine [Tonemill](https://github.com/tonemill-dev/tonemill)
- `crates/session`: plays the music live, keeps the timeline and goes back in it
- `crates/export`: writes stretches to WAV and MIDI
- `crates/cli`: the command-line renderer
- `crates/wasm`: the engine for the browser
- `web`: the page
- `web/listen`: a tool to compare builds of the engine by ear, described in [its README](web/listen/README.md)
- `web/speed`, `tools/same-sound`: tools to show that a change makes the engine no slower and is not heard, described in [Working on the sound](docs/working-on-the-sound.md#show-that-a-change-is-not-heard)
- `docs`: what the product does, how the page behaves, how the engine is designed and how the program is released

`AGENTS.md` lists the checks to run before a push, and which document decides what. [`CONTRIBUTING.md`](CONTRIBUTING.md) is for anyone who wants to report or change something, and [`SECURITY.md`](SECURITY.md) says how to report a vulnerability.

## License

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option. The build collects the licenses of the libraries that the page uses in `licenses.txt`, which is published with it.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
