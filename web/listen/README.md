# Listening tool

A page for comparing versions of the music by ear, without knowing which is which. All versions of a block play at the same time, computed by the engine as you listen, and you hear one of them. Switching keeps your place in the music.

It is a development tool. It runs on your own computer, for itself or for your local network, and is not part of the published page.

## Start a session

From `web`, after `npm ci`:

```sh
npm run listen -- listen/example.json
```

This builds the engine of every branch and commit that the session names, tries every version for a moment, and opens the page at `http://127.0.0.1:47840/`. Stop it with Ctrl+C.

The first engine takes a minute or so to build, and each further commit about 15 seconds. An engine is built once per commit and kept in `target/listen`, about 1 GB with the compiled libraries. You can delete that folder at any time.

The session file is read at the start. After a change to it, or a new commit on a branch that it names, start the command again.

| Option | What it does |
| --- | --- |
| `--port 47840` | Serves the page on another port. Your answers belong to the address, so another port begins without them |
| `--lan` | Serves the page to other devices on your network, over HTTPS |
| `--no-open` | Does not open the browser |

### On another device

With `--lan`, the command prints an address for every network that the computer is in. The page needs HTTPS there, because browsers share memory between threads only on the same computer or over a secure connection. The certificate is made on your computer, with `openssl`, and signed by nobody else, so the browser warns once: choose to go on ("Advanced", then "Proceed" in Chrome). Everybody on the network can open the page while the command runs. The music is computed by the device that plays it.

## Listen

Every key is listed on the page. They are grouped for a QWERTY keyboard, so that you can leave both hands in place with your eyes closed: how you hear the music under the left hand (S for solo, D for mono), playback on the right home row (H, J, K, L), and your verdict on the row above (Y, U, I and P). The page never makes a sound of its own.

- A block starts when you press K or the space bar, and goes on for as long as you like.
- Repeating covers the ten seconds that follow the moment you press R.
- A verdict or a preference goes to the version you hear. With the mouse, you can give one to any version.
- Nothing you type in a remark counts as a shortcut. Esc or Enter leaves the field.

While you listen to one block, the next one is prepared, so that going on to it takes no time. Going back to an earlier block takes a few seconds of silence. So does a jump back over more than about 40 seconds.

Answers stay in the browser. "Copy as text" gives a line per block, and the key in base64 at the end, so that you do not read it by accident. To decode it:

```sh
echo 'cGFkczogMT1ib3dlZE1ldGFs' | base64 --decode
```

"Save as JSON" writes `answers.json`, with the key in plain text and the build, scene, seed and changes of every version. If you change an answer after the key was shown, both formats say so.

Answers belong to what a block sounds like. If a branch has moved on or you change a version, the block asks again, with new numbers. A new title or text changes nothing. "Start over" forgets all answers of the session and shuffles the numbers.

## Describe a session

A session is one JSON file. [`example.json`](example.json) compares two builds, two instruments of one element, and three amounts of reverb with a hidden pair.

| Field of the session |                           |
| -------------------- | ------------------------- |
| `title`              | Heads the page            |
| `intro`              | Optional text below it    |
| `blocks`             | The comparisons, in order |

| Field of a block |  |
| --- | --- |
| `id` | Names the block in the answers |
| `title` |  |
| `listen` | Optional: what to listen for |
| `versions` | One to eight versions |
| `element` | Optional: the element that the block is about. It can then be heard alone as well as in the mix |
| `view` | How the block starts: `mix` (the default) or `alone` |
| `matchLoudness` | `false` for a block that compares levels. The default is `true` |
| `hiddenPair` | `true` plays one version, chosen at random, under two numbers. This leaves room for seven versions. The default is `false` |

| Field of a version |                                                        |
| ------------------ | ------------------------------------------------------ |
| `id`               | Names the version in the answers                       |
| `name`             | What the key says. The default is the id               |
| `instrument`       | The only instrument that the block's `element` may use |

These fields can be in a version, or in the block for all of its versions:

| Field | Default |  |
| --- | --- | --- |
| `build` | none | A branch, a tag or a commit, or `working-tree` for the checkout as it is, with changes that are not committed |
| `scene` | `everyday` | A scene as on the command line. Its values are those of the build |
| `seed` | `1` |  |
| `start` | `0` | The moment of the timeline that the block starts with, as `1:02:03`, `2:03` or `3.5` |
| `changes` | none | What a listener does, in the format of `soundscape render --changes`. Without `at`, a change happens at the start of the timeline |

A version's own field replaces that of the block. Only `changes` add up: those of the block come first at the same moment.

A block with an `element` cannot change the scene on the way, because that would bring back the elements that are silent when one is heard alone.

If you use a hidden pair, do not say so in `listen`. How differently somebody judges the two shows how much a slight preference means in the rest of the block.

## How it works

Each version runs in a Worker of its own, and once more for the element alone. The Workers write into rings of shared memory that hold a minute of sound, 20 seconds of it ahead of what is heard. Positions count from the start of the block and are the same on every ring, which is what keeps versions in step. One mixer in the audio thread reads them. If one ring runs out, all versions wait.

Every change of what is heard is a crossfade of 16 ms. Gains that add up to 1 suit nearly identical sounds, and gains whose squares do suit unrelated ones. The mixer measures what both sides have in common during the crossfade and corrects the gains by it, so that the level stays level in both cases. A key that is pressed during a crossfade takes effect after it.

Loudness is measured over the first three minutes of the block, as ITU-R BS.1770 defines it. All versions, alone and in the mix, are brought to −27 LUFS, or lower together if a peak would come within 3 dB of full scale. With `matchLoudness` off, they share one gain. If later peaks are cut off, the page says so.

With "Alone", the other elements play at the lowest level that still counts as playing, more than 120 dB below full scale, so that the notes do not change. The reverb and echo of the element stay.

## Builds of other commits

The command unpacks a commit into `target/listen/source` and runs that commit's own `cargo xtask wasm` there. Of the result, the tool uses only `LiveSession`: its constructor and `execute`, `render`, `takeUpdates` and `free`. These have been the same since scenes were added to the engine.

If a build lacks one of them, or refuses a scene, an instrument or a change, the command stops before the page opens and names the build, the version and the reason. It cannot notice a method that kept its name and means something else.
