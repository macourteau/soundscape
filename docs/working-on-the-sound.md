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

Everything is in `crates/engine/src`.

| To change | Look in |
|---|---|
| Levels, reverb, echo and the instruments of a scene | `scenes/values.rs` |
| An instrument: partials, envelope, filter, sends, width | the file of its element in `instruments/` (`pads.rs`, `bells.rs`, …), `instruments/piano/`, `instruments/electric_piano.rs` |
| Low cuts, moving bands, room for the leads, reverb and echo settings, saturation, limiter | `mixer/wiring.rs`, one table |
| The compressor on the whole mix | `mixer/glue.rs`, with its settings in `mixer/wiring.rs` |
| How an effect works | `effects/` |
| Drum patterns, harmony, melodies, how often something plays | `composer/` |

Instruments and settings are plain tables of numbers in units you know: hertz, seconds, and gains from 0 to 1 or in decibels.

## Hear a change

The same scene and seed always give the same notes, so a render before and one after a change can be compared sample by sample.

```sh
cargo run --release -p soundscape-cli -- render --scene deep --seed 5 --start 4:00 --length 1:00 --mix --stems --midi --out before
```

`--stems` writes each element, the reverb and the echoes to files of their own, behind all of their processing; together they add up to the sum that goes into the master. Open them in a DAW to try an idea before you write code: an equalizer or a compressor that works there gives you the numbers for the table.

To hear one instrument at a fixed level, pass a file with `--changes`:

```json
[
  { "at": "0", "set": { "instruments": { "element": "leads", "allowed": ["grandPiano"] } } },
  { "at": "0", "set": { "level": { "element": "leads", "range": { "low": 600, "high": 600 } } } }
]
```

For a decision, compare blind. The [listening tool](../web/listen/README.md) plays versions from different branches or commits in step and at equal loudness, without saying which is which. Change one thing per block, give all other instruments a fixed choice, and use `hiddenPair` for small differences: if the same version gets two different verdicts, the difference is too small to decide on. Keep a session to a few blocks with short passages, and compare versions over the same few seconds: a block plays on while you listen. One fault was thought to be in the later of two versions only because it began a minute into both.

## What the tests hold on to

- Scenes are within 2 dB of each other in loudness.
- The master's limiter hardly acts, even with a slider at its maximum.
- Repeats of an echo never take level from a note that still rings.
- On one speaker, no tone loses more than a few decibels.
- Neighbors in kind stay distinguishable, and any instrument can turn into another one without a jump.
- The engine stays fast enough for a slow laptop, and all of its state fits into the snapshot.

If a test fails after a deliberate change, first find out what it protects. Its limit can change, with a row in the decisions file that gives the reason.

Random pieces are searched for the faults listed above. `cargo test` runs a few of them. The long search takes as many minutes as you give it. For each kind of fault and instrument it prints the worst case and a command that renders it:

```sh
SOUNDSCAPE_FUZZ_MINUTES=5 cargo test -p soundscape-engine --lib long_fuzz -- --ignored --nocapture
```

Measurements miss things. A piano block was heard as trilling while every number was fine, because the search ended at 17 tremors a second and this one had 21. Treat a verdict by ear as the result, and a measurement that disagrees with it as a measurement to improve.

## Propose a change

1. Say in an issue what you hear, with the scene, the seed and the time, or with a scene link from the page.
2. Make the change on a branch. Smaller changes are easier to compare and quicker to merge, but one that addresses several concerns at once is fine if they belong together.
3. In the pull request, describe the difference as you hear it and give one or two passages that show it. A session file for the listening tool is best: the owner can then compare your branch with `main` blind.

Changes of the sound are merged after the owner has heard them.
