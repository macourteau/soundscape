# Soundscape on Tonemill

- **Status:** Draft. It is worked out once Tonemill has its effects and instruments.
- **Date:** 2026-12-27

## Problem

`crates/engine` mixes sound with music. Its mixer has a fixed set of tracks and buses in stereo, effects read chords and elements, bars have four beats, and reverb and echoes run at fixed inner rates.

**Goals.** Soundscape plays through [Tonemill](https://github.com/tonemill-dev/tonemill), an audio engine in which everything is a node in a graph. `crates/engine` keeps what is music: the composer, the scenes, and the graph that they play. Where the two do not fit, Soundscape changes, because Tonemill is made for no single application.

**Done when**

- Soundscape plays the same notes as commit 231e4e9, and the owner has listened to its sound.
- The page plays at least 32 times faster than real time, as it does today.
- Music can also be in 3/4, chosen by a control on the page.
- What Tonemill replaces is deleted from `crates`.

## What is settled

- `crates/engine` and the page stay as they are until Tonemill has what they need.
- Soundscape asks Tonemill for exact nodes only, because seeking continues from snapshots.
- Ids of nodes follow from fixed names, so that the same seed gives the same music.
- A tick stays 14,700 of Tonemill's units of time, and the control step may stay 128 samples.
- Echoes and reverb run at the full rate.

## Open

- How much of its past the page keeps. At the full rate a snapshot may take up to 8 MB, against 1.5 MB at most today, so there will be fewer of them, or a jump far back takes longer.
- Which algorithms move to Tonemill, and how their output is compared with today's.
- What becomes of `crates/export` beside `tonemill-files`.

## Out of scope

- A mixer view. The page has none, and it is discussed again after the move.
