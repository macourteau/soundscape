# Sound engine

- **Status:** Approved
- **Date:** 2026-12-23

## Problem

The [feature set](../feature-set.md) needs endless generated music that plays for hours in a hidden tab, can return to any moment of the last hour exactly, and can be exported afterwards. GitHub Pages cannot send the headers that shared memory between threads needs.

**Goals.** One engine for browser and command line, exact replay, and instruments and effects that can be added without touching the rest.

**Done when**

- The command line renders any scene to a mix, stems and MIDI.
- Playback continued from any snapshot is identical to uninterrupted playback in the same build, including notes and tails that began before it.
- The browser and command line play the same notes and sound the same. Their samples may differ inaudibly.
- An hour plays in a hidden tab without a gap in Chrome. Automated tests play without gaps in Chromium, Firefox and WebKit.
- The engine runs at least 8 times faster than real time on the development machine slowed 4 times, standing in for an older laptop.

## Approach

![Components](diagrams/2026-12-23-sound-engine-components.svg)
(source: diagrams/2026-12-23-sound-engine-components.mmd)

**Engine.** Given a seed and timed control changes, it produces audio blocks and the events behind them. It has no clock, files or browser calls. Inside it, the *composer* emits timed notes and changes of chord, instrument and echo; the *mixer* turns them into sound.

![Signal path](diagrams/2026-12-23-sound-engine-signal.svg)
(source: diagrams/2026-12-23-sound-engine-signal.mmd)

Every track and bus has effect slots, one destination and any number of sends; the master has slots only. A table in the engine describes the connections, which must not form a loop. An effect that looks ahead declares its latency, and paths that meet are delayed to match. Reverb and echo sends belong to the track, scaled by the element's level, so a dry instrument stays dry while a wet one replaces it. The return of an echo rises faster than its control and flattens, so that repeats are heard and no first repeat is louder than its note. Pads send nothing to the echoes: the held chord would cover its own repeats. A second, long echo of 1, 2 or 4 bars stays closed until the composer opens it for a phrase whose repeats fit the chords they meet. An instrument turns into one that resembles it on the same track. While any other one replaces it, its element has two tracks; the outgoing one is released once its last note has faded, or faded quickly if a third is needed.

An instrument can drive each note into a soft curve that adds harmonics. It bends every note on its own, before they are added, because a curve on several notes makes tones between them, some low enough to beat with the bass. The voices of an instrument can also differ in pitch and filter and wander slowly. In pitch, all partials of a voice move by the same few tenths of a hertz, so that two voices on one note beat slowly in every register.

In a struck sound that curve is the pickup of an electric piano. Each partial is the speed of a tine, multiplied by the slope of a magnetic field where the tine is. The harder the stroke and the lower the key, the wider the tine swings, so strong notes get more harmonics, which fade before the note does. The keys differ slightly and always in the same way. A damper can fall on a released note. The whole sound can lean slowly from side to side: one side gets exactly what the other one loses, so that nothing moves on one speaker.

A held sound made of sines can have breath: noise around the first four partials of each note, as wide and as bright as they are. It belongs to the note, so it follows the same envelope and goes through the same curve. Every note has noise of its own, because the same noise in two notes of a chord would add up. The partials can also be those of a pulse wave whose width moves slowly. While it moves, either the fundamental stays level, as a bass needs it, or the power of the whole, which keeps a chord equally loud.

Noise that moves, like wind far away, changes its color and not its loudness, which stays in the listener's range. Every note reads another part of the white noise, so two that overlap while one instrument replaces another are independent, like any two sounds.

A piano follows the physics of a real one. The contact of hammer and string is computed at every stroke, so a stronger one is brighter and not only louder. Its strings are stiff, which puts their partials a little above exact multiples, and its octaves are stretched to match. The strings of a key are tuned slightly apart and pull at one bridge, so a note fades quickly at first and slowly later. Knocks sound in a soundboard, and strings that nobody plays sound along. The pedal changes with the harmony.

When the music changes an instrument by itself, it goes towards a distant one in up to three steps, through instruments that the listener allows. Some instruments weigh a third of the others whenever one is chosen, so they are heard less often, but one of them plays if nothing else is allowed. A step leads to an instrument that resembles the present one, or across a bridge: a listed pair that different methods make and that sounds nearly the same.

A scene lists the instruments that it allows for every element, also for one that is off, so an instrument is heard only where a scene names it or the listener allows it. A scene change glides every control to the new scene's value and replaces the instruments it excludes. Cancelling glides back to the earlier values and brings back the instruments that were leaving.

**Session.** It owns the engine and everything about time: the control log, branches, snapshots, seeking, recording and export. For a seek it runs a second engine in the background until that one reaches the target, then fades between the two. Playback always comes first; seeks and exports use the time left over.

**Hosts.** In the browser, the session runs in a Web Worker about 200 ms ahead of the listener, hidden or not. The audio thread only plays finished blocks. Master volume and pause come after that buffer and act at once; other controls are heard about 200 ms later.

### Structure

| Location | Responsibility |
|---|---|
| `crates/engine` | Modules `composer`, `instruments`, `effects`, `mixer`, `scenes` (with the controls and their ranges) and `dsp`: filters, oscillators, envelopes and other building blocks that instruments and effects share |
| `crates/session` | Log, branches, snapshots, seek, playback state |
| `crates/export` | WAV, stem and MIDI writers |
| `crates/cli` | Command-line renderer |
| `crates/wasm` | Browser bindings |
| `web/audio` | Worker, player and browser storage |

### Boundaries

| Boundary | Contract |
|---|---|
| Composer to mixer | Events carry exact times. The composer knows whether an element is switched on, so that the drone and bass can share the low range and bells and leads can take turns. It never sees levels, so moving a slider changes no notes. |
| Instrument | Receives notes, harmony and profile values. Its whole state is part of the snapshot, and it allocates no memory while playing. |
| Effect | Stereo in, stereo out. Receives tempo and harmony, with the same state and memory rules. |
| Page to session | One command per listener action in the feature set. An invalid command is refused with a reason and changes nothing. |
| Session to page | Notes, planned notes for the next 15 seconds (sent again when a control changes them), chords, element levels, control values, current temperature, the seek question, progress and errors. |
| Session to player | Audio blocks in order. If none is ready, the player outputs silence and reports the gap. |

The control log stores results, not button presses: "Less of that" is stored as the new level of the element it chose.

### Sound format

Time is counted in ticks of 1/48,000 second. The composer, the transport, the controls, snapshots and saved times know no other unit, and everything advances in blocks of 128 ticks. The page plays one sample for each tick. Audio is 32-bit float; oscillator phase, and filter or feedback state that needs it, is 64-bit. Audio files are 24-bit. A recording longer than about four hours continues in a second file, because of the WAV size limit.

The engine can generate the sound at any whole rate from 8,000 to 192,000 Hz. A block then has as many samples as fall into its 128 ticks, and a note starts at the sample nearest to its tick, so the notes and their times are the same at every rate. From 44,100 Hz up the sound is the same too, within about 0.2 dB in every octave up to 16 kHz:

- Instruments, equalizers and compressors compute their coefficients for the rate. Noise is shaped so that the filters behind it let the same through.
- Reverb and echoes are networks of delays in whole samples, which another rate would tune differently. They run at 48 kHz, between two converters. What the converters add in latency is declared like any other.
- Partials stop at 16 kHz, or at 45% of a lower rate, so that nothing folds back.

A lower rate has no room for the highest sounds. Reverb and echoes end at 42% of it, and in the two octaves below half the rate, waves behind an open filter are up to 3 dB too loud. Noise keeps its level there too.

What a rate above 48 kHz adds is only noise above 24 kHz, about 45 dB or more below the whole mix. The highest rate decides how much room a block takes; at four times as much, single precision no longer holds how little a slow filter changes from one sample to the next. In the browser the rate is a constant, so the page pays next to nothing for the others.

The command line offers all of these rates. MIDI and replay files are the same at every one, stems still add up to the mix before the master, and every file keeps its exact start and length. A long file is split after about two hours at 96 kHz and one at 192.

The master makes the mix 6 dB louder just before its limiter. The built-in scenes then come out at about -20 LUFS and do not reach the limiter. Stems are taken before the master, so their sum is 6 dB below the mix file. They have the same start and length as the mix. MIDI files follow a gliding tempo, mark instrument changes with text, and write each pitch as the nearest standard note.

### History

Snapshots are taken every 10 seconds and kept in memory for 5 minutes. One a minute is also saved in browser storage with the log up to that point, and kept for an hour. Both cover the current branch and the one before it. If storage is unavailable, seeking reaches back 5 minutes and the page says so.

A snapshot is about 1 MB and never more than 1.5 MB, so history takes up to 90 MB of memory and 180 MB of storage. The largest combination of instruments and effects must fit that limit, which tests check; it is what bounds long delays in effect slots. The shared echo reaches 2 seconds, enough for one beat at the slowest tempo; the long one reaches 32, four bars, in mono at a low sample rate. At the target speed the slowest seek takes about 9 seconds, and most take under 2.

A reopened page continues from its saved timeline. If the engine has been updated since, exact replay is impossible: the page keeps the scene and settings and starts a new timeline.

## Critical procedures

**Exact replay** (protects seeking, recording and export).

- Every musical decision is computed from the seed, element, time slot and purpose, never from a running random sequence. Moving one slider therefore does not reshuffle other elements.
- Musical decisions use whole-number arithmetic, so small rounding differences between processors never change a note.
- The next 15 seconds of harmony are fixed. Later harmony is planned again when a harmony control, the scene or the tempo changes.

**Seeking** (protects the promise that each choice sounds as labelled).

1. Fix the target when the listener asks, and keep playing.
2. If a control changed between the target and now, or a logged change is still waiting to be replayed, obtain a choice: from the listener, or "Replay my changes" when the tab is hidden.
3. Restore the last snapshot before the target.
4. Run silently to the target, then fade over at most 4 seconds. For "Keep current settings", controls glide to today's values during that fade, and the instruments they exclude are released.
5. If playback is paused, do all of this but stay paused at the target.
6. After a hidden-tab seek, offer the other two choices until playback catches up with the point the seek started from. A late choice takes effect where playback is, without another jump. It uses the settings saved at the seek or at the target, except for controls changed since.

Each seek starts at most one new branch, so "Return to where I was" keeps working. It starts at the first departure from the log: the second or third choice, or a control changed during replay. A control change keeps the remaining logged changes, except those for that control.

An export renders the timeline as shown, which is always one branch. "As heard" continues from a snapshot. "As a finished piece" takes only the musical position from it: empty effects, long notes started again, and at the end no new notes until the output is nearly silent. Stems and MIDI follow the same choice, except that the notes of a finished piece end where they are released. A live recording captures what was heard, jumps included. A replay file holds the seed, the first settings, the whole control log of the timeline shown and the engine's version; the command line renders it again from the beginning.

**Saving** (protects against a crash leaving a snapshot without its log). A snapshot and its log are written in one storage transaction.

## Decisions

| Decision | Alternatives rejected | Reason |
|---|---|---|
| Engine in a Worker, 200 ms ahead | Engine on the audio thread | Seeking, saving and planning can then never cause a dropout. Tested in Chromium without shared memory: no gaps at 50 to 200 ms. |
| Buses with a destination and sends, set in a table | Routing the listener can change | Any bus can feed another, with a known order and state size. Feedback stays inside effects such as the echo |
| Reverb and echo shared by default | One per track | A second of stereo delay adds 375 KB to every snapshot |
| Snapshots plus control log | Keeping the audio | An hour of audio needs 1.4 GB and cannot be continued differently |
| "Keep current settings" takes effect at the target | Applying it 30 seconds earlier | Every branch then replays exactly, and one procedure serves all three choices. Echoes of the old settings fade within seconds. |

## Test plan

| Unit | Tests cover | Coverage target |
|---|---|---|
| `engine/composer` | Shared harmony, register ownership, note fit with the next chord, key and mode permissions, change spacing, temperature leaving note count and tempo alone, at least 80% of the pairs of an element connected in up to three steps, as a mean over the elements, and at least 40% for each element that a scene turns on | 90% |
| `engine/instruments`, `engine/effects`, `engine/dsp` | Pitch, decay, silence after release, stability at extreme settings, equal loudness of the instruments of an element, even morphs, the difference between the two sides of a bridge, no allocation | 85% |
| `engine/mixer`, `engine/scenes` | Track replacement, sends, snapshot size, loudness of every scene, also at a low volume, and the limiter at rest | 90% |
| `session` | Branching, seek choices and late choices, invalid commands | 90% |
| `export` | Valid files read back by an independent reader; both ways to save, with notes crossing either end | 85% |

`cli`, `wasm` and `web/audio` are thin and are covered below, with only the page faked.

| Integration scenario | Proves |
|---|---|
| Restore at random moments, during instrument changes and after a second seek; compare samples | Exact replay |
| Render the same session natively and in WASM; notes match exactly, audio within an inaudible difference | One engine everywhere |
| Move each level; no notes change. Switch the bass off; the drone takes the low range | Composer and mixer are separate |
| Change scene during an instrument change, then cancel; seek while paused | Scene changes, track limits, paused work |
| Sum stems; compare with the mix before the master | Stems are complete |
| Drive every page command in Chromium, Firefox and WebKit; close during a save; reopen after an engine update | Page, player and storage contracts |
| Run the slowest seek, an export and a recording together during live playback; the player reports no gap | Playback comes first |
| Measure speed and slowest seek on every change | Performance targets |

**Manual checks:** the hidden-tab hour, and listening through whole work sessions.

## Build order

As in the [feature set](../feature-set.md#first-version-and-later), with one addition: a plain tone through session, Worker and player comes first, to check hidden tabs and media keys in Chrome.

## Out of scope

- The page's interface and code stack: a separate design.
- Stems from the page, and rain, surf and gongs: later versions.
- Sharing a session by link: updates to the engine would change the sound.
