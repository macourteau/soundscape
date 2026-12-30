# Working on the sound

For anybody who wants to change how Soundscape sounds: mixing engineers, sound designers, and the AI assistants they work with. No knowledge of the code is assumed.

[`CONTRIBUTING.md`](../CONTRIBUTING.md) covers building and pull requests. The [design](design/2026-12-23-sound-engine.md) explains the signal path and why it is built that way. Its [decisions file](design/2026-12-23-sound-engine.decisions.md) has a numbered row for every choice, with the reason and the measurements behind it. Search it for an instrument, an effect or a scene before you change one: many numbers that look arbitrary come from a comparison by ear. [Sound research](sound-research.md) collects what the literature says.

## What it should sound like

Good background music to work with, that somebody can listen to for hours, mostly on headphones. It should stay interesting without asking for attention. In comparisons by ear, these helped:

- a bass that leads, with noise and drones well behind it;
- a clean low range: everything but the bass is cut below 200 to 300 Hz while a bass plays;
- drums that can be heard where a scene has them, without hits that are bright or fall in odd places;
- instruments modelled on real ones, down to the irregularities;
- movement that is slow and hardly noticed: in tone, in width, in the harmony.

They describe the scenes there are. Another scene can work in another way.

These faults spoil any scene: tones that trill or flutter against each other (4 to 20 times a second), tails that are cut off, notes that pile up or duck, hiss that covers the music, attacks that sound like a burst of noise.

## What is welcome

Instruments, scenes, effects, ways to generate notes, drum patterns, and anything that improves the mix or the master. Ideas without code are welcome too, for instance as settings from a DAW on rendered stems.

## Where to change what

What is played, and by which instrument, is in `crates/engine/src`. What happens to the sound of the instruments is in `crates/sound/src`, as a graph of nodes of the audio engine [Tonemill](https://github.com/tonemill-dev/tonemill).

| To change | Look in |
| --- | --- |
| Levels, reverb, echo and the instruments of a scene | `engine/src/scenes/values.rs` |
| An instrument: partials, envelope, filter, sends, width | the file of its element in `engine/src/instruments/` (`pads.rs`, `bells.rs`, …), `piano/` and `electric_piano.rs` there |
| Drum patterns, harmony, melodies, how often something plays | `engine/src/composer/` |
| Low cuts, moving bands, room for the leads | `sound/src/bands.rs` |
| Echoes and the reverb | `sound/src/echoes.rs`, `sound/src/reverb.rs` |
| How much an instrument sends to them | `sound/src/sends.rs` |
| The compressor on the whole mix, saturation, limiter | `sound/src/master.rs` |
| What leads where | `sound/src/graph.rs` |
| How an effect works | Tonemill |

The folders `effects` and `mixer` in `crates/engine/src` are left from an earlier way to make the sound, and most of what is in them is not heard. The graph still takes how levels, sends and echoes follow the controls from `mixer`.

Instruments and settings are plain tables of numbers in units you know: hertz, seconds, and gains from 0 to 1 or in decibels.

## Hear a change

The same scene and seed always give the same notes, so a render before and one after a change can be compared sample by sample.

```sh
cargo run --release -p soundscape-cli -- render --scene deep --seed 5 --start 4:00 --length 1:00 --mix --stems --midi --out before
```

`--stems` writes each element, the reverb and the echoes to files of their own, behind all of their own processing. Together they add up to the main mix before the glue. For something close to `mix.wav`, put a compressor, a saturation and a limiter on their sum: `crates/sound/src/master.rs` has the values. Open them in a DAW to try an idea before you write code: an equalizer or a compressor that works there gives you the numbers for the table.

To hear one instrument at a fixed level, pass a file with `--changes`:

```json
[
  { "at": "0", "set": { "instruments": { "element": "leads", "allowed": ["grandPiano"] } } },
  { "at": "0", "set": { "level": { "element": "leads", "range": { "low": 600, "high": 600 } } } }
]
```

For a decision, compare blind. The [listening tool](../web/listen/README.md) plays versions from different branches or commits in step and at equal loudness, without saying which is which. Change one thing per block, give all other instruments a fixed choice, and use `hiddenPair` for small differences: if the same version gets two different verdicts, the difference is too small to decide on. Keep a session to a few blocks with short passages, and compare versions over the same few seconds: a block plays on while you listen. One fault was thought to be in the later of two versions only because it began a minute into both.

## Show that a change is not heard

Faster or tidier code should sound as before. Three programs compare two checkouts to show that it does. Put the version to compare with beside your own, for instance with `git worktree add ../before main`. Each program exits with 0 only if it finds no difference that counts.

### Digests

They compare every event and every sample, for changes to the composer and the instruments that leave the arithmetic as it is. They play through the engine's own mixer and not through the graph, so for a change in `crates/sound` use the [same-sound tool](#same-sound), which says `exact` where no sample differs.

```sh
mkdir -p out
cargo run --release -p soundscape-engine --example digests --manifest-path ../before/Cargo.toml > out/before.txt
cargo run --release -p soundscape-engine --example digests > out/after.txt
cargo run --release -p soundscape-engine --example digests -- out/before.txt out/after.txt
```

The two commands with an output file each play 15 minutes of every scene at 8,000, 44,100, 48,000 and 192,000 Hz, and print a digest for every minute of the events, each stem, the mix and the output. On the way, the scene changes, every element gets another instrument, and an engine that goes on from the music alone takes the place of the first one three times, as in a seek. They use every processor core, unless you add `-- --jobs 6`: with six, one takes about two and a half minutes. Both builds need the same version of Rust. A version from before this program needs a copy of `crates/engine/examples/digests`.

The last command says whether events and sound are the same. If not, it names the first minute that differs and the stems that differ in it. If only the mix and the output do, look at how the stems are added up. If all stems do, a single one can be the cause, because the compressor on the whole mix hears it and moves the others. The same-sound tool then tells by how much each one has changed.

### Same sound

This one renders with the command line, so it hears what a listener does. It is for changes of the graph, and for changes of the arithmetic, which round differently. It says whether the difference stays 30 dB below the sound everywhere. Its [README](../tools/same-sound/README.md) tells how to run it, and what it misses. The events still have to be the same: the first line of the digests says so.

### Speed

```sh
node web/speed/compare.ts ../before .
```

This builds both engines for WebAssembly and lets them take turns. Each plays a minute of Everyday ten times, and as often with every element off, which takes about a minute in all. What counts is the processor time of the fastest runs. If one of the two cases takes more than 2% longer than before, the program fails.

The same code compared with itself gave differences of up to 0.3% in three trials, one of them on a very busy machine. For a result close to the limit, use `--rounds 30`. `--most 3` sets another limit, for instance for several steps together.

## What the tests hold on to

- Scenes are within 2 dB of each other in loudness.
- The master's limiter hardly acts, even with a slider at its maximum.
- Repeats of an echo never take level from a note that still rings.
- On one speaker, no tone loses more than a few decibels.
- Neighbors in kind stay distinguishable, and any instrument can turn into another one without a jump.
- The engine stays fast enough for a slow laptop.
- After a seek, every stem is soon about as loud as it was the first time.

If a test fails after a deliberate change, first find out what it protects. Its limit can change, with a row in the decisions file that gives the reason.

Random pieces are searched for the faults listed above. `cargo test` runs a few of them. The long search takes as many minutes as you give it. For each kind of fault and instrument it prints the worst case and a command that renders it:

```sh
SOUNDSCAPE_FUZZ_MINUTES=5 cargo test -p soundscape-sound --lib long_fuzz -- --ignored --nocapture
```

`cargo test` runs short forms of the longest comparisons, with a few scenes instead of all. After a change to the glue, the levels or the way instruments come and go, run the long ones as well. They take some minutes:

```sh
cargo test --workspace --lib -- --ignored --skip long_fuzz
```

Measurements miss things. A piano block was heard as trilling while every number was fine, because the search ended at 17 tremors a second and this one had 21. Treat a verdict by ear as the result, and a measurement that disagrees with it as a measurement to improve.

## Propose a change

1. Say in an issue what you hear, with the scene, the seed and the time, or with a scene link from the page.
2. Make the change on a branch. Smaller changes are easier to compare and quicker to merge, but one that addresses several concerns at once is fine if they belong together.
3. In the pull request, describe the difference as you hear it and give one or two passages that show it. A session file for the listening tool is best: the owner can then compare your branch with `main` blind.

Changes of the sound are merged after the owner has heard them.
