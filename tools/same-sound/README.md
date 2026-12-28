# Same sound

Says whether two builds of the engine sound the same when their samples are not. It is for changes that should not be heard, such as faster arithmetic. For a change that moves code and nothing else, the [digests](../../docs/working-on-the-sound.md#show-that-a-change-is-not-heard) are quicker and stricter.

It needs Python 3 with numpy and scipy (`python3 -m pip install numpy scipy`), and a checkout of each version:

```sh
git worktree add ../before main
python3 tools/same-sound/render.py ../before out/before
python3 tools/same-sound/render.py . out/after
python3 tools/same-sound/same_sound.py out/before out/after
```

`render.py` builds the command-line program of the checkout and plays 96 pieces of a minute: the six scenes and a tour of the instruments, each with three seeds, a third of them again at 44.1 and 96 kHz, and one piece with a change of scene. Its folder is emptied first. `--quick` leaves 18 pieces, the scenes at 48 kHz, for a first look. `--jobs` limits how many run at a time, in both programs.

With five jobs, a full render takes five to nine minutes and 21 GB of disk, and `--quick` less than two minutes and 3 GB. Comparing two full folders with two jobs takes about two minutes. Delete the folders afterwards.

## What it says

The verdict is `same`, with exit code 0, if both builds play the same notes and every stem and every mix is one of these:

|  |  |
| --- | --- |
| exact | The files hold the same samples, which are rounded to 24 bits |
| follows | In every third octave of every 85 ms, the difference is at least 30 dB below the sound. No level is then off by more than 0.3 dB |
| silent | Nothing is to be heard in either build, which proves nothing |

Anything else makes it `different`, with exit code 1. A stem has then `changed`, if its waves are still the same ones, or it was `redrawn`, if its tones start at other places in the cycle or its noise is another one. The program prints how much louder the stem got on average, and lists the largest differences of each kind, with the time in the piece, so that you know where to listen: level, color, balance, width, tremor, attacks, ringing, delay, pitch, noise floor, tails and clicks.

Different does not mean worse, and with a redrawn stem it need not even mean audible. Other phases or other noise make single bands and moments several decibels louder or quieter by chance: up to 9 dB in five seconds of a drone, 6 dB in the reverb. The program cannot tell that from a real change, so a change that redraws a stem has to be compared by ear.

## What it misses

- That a difference 30 dB below the sound is inaudible follows from how the ear masks sounds. Nobody has tested it by listening.
- Clicks in a stem that follows. One place in 10,000 may be further off, and there it does not look for clicks. The fault search in `cargo test` does.
- Notes of noise and tuned noise, chords and echoes, which are not in a MIDI file. The digests compare all events.
- Seeks, and most changes of scene and instrument: only one piece has any. All pieces are from the first 23 minutes of the music.
- Instruments that no piece plays, or never alone in their stem, and stems that are silent in all renders at some rate. The program lists them.
- Many small steps in one direction. Compare with the last version that somebody approved by ear too, and not only with the one before.

## Change it

`describe.py` measures one sound, `differences.py` compares the measurements of two and holds the least amounts that count. Run the tests in this folder with `python3 -m unittest`. CI does not run them.
