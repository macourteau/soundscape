# Sound engine

- **Status:** Approved
- **Date:** 2026-12-23

## Problem

The [feature set](../feature-set.md) needs endless generated music that plays for hours in a hidden tab, can return to any moment of the last hour, and can be exported afterwards. GitHub Pages cannot send the headers that shared memory between threads needs.

**Goals.** One engine for browser and command line, the same music at every return, and instruments and effects that can be added without touching the rest.

**Done when**

- The command line renders any scene to a mix, stems and MIDI.
- Playback continued from any moment of the history has the same notes as uninterrupted playback in the same build, in a sound that may swell differently.
- The browser and command line play the same notes and sound the same. Their samples may differ inaudibly.
- An hour plays in a hidden tab without a gap in Chrome. Automated tests play without gaps in Chromium, Firefox and WebKit.
- The engine runs at least 8 times faster than real time on the development machine slowed 4 times, standing in for an older laptop.

## Approach

![Components](diagrams/2026-12-23-sound-engine-components.svg) (source: diagrams/2026-12-23-sound-engine-components.mmd)

**Engine.** Given a seed and timed control changes, it produces audio blocks and the events behind them. It has no clock, files or browser calls. Inside it, the _composer_ emits timed notes and changes of chord, instrument and echo; the _performer_ turns them into sound, with a graph of nodes of the audio engine Tonemill. [Soundscape on Tonemill](2026-12-27-soundscape-on-tonemill.md) says how the two work together.

![Signal path](diagrams/2026-12-23-sound-engine-signal.svg) (source: diagrams/2026-12-23-sound-engine-signal.mmd)

Every track is a node with an instrument and leads to the bus of its element. A bus is a mix with an equalizer and a level behind it. All buses lead to one main mix, and that to the master. A node that looks ahead declares its latency, and paths that meet are delayed to match. Reverb and echo sends belong to the track, scaled by the element's level, so a dry instrument stays dry while a wet one replaces it. The return of an echo rises faster than its control and flattens, so that repeats are heard and no first repeat is louder than its note. A bell or a lead often still rings when its repeat arrives, and half a cycle apart the repeat would take the tone away. Repeats therefore arrive exactly on time, and tones that echo are tuned to the nearest frequency that makes whole cycles from one repeat to the next, at most 0.5 Hz away at 60 beats a minute. A repeat then adds to its tone. Struck tones also start where a tone that has always sounded would be in its cycle, so that a note adds to what still rings of earlier ones. Plucked basses are the exception: they echo a little and are not tuned. Pads send nothing to the echoes: the held chord would cover its own repeats. A second, long echo of 1, 2 or 4 bars stays closed until the composer opens it for a phrase whose repeats fit the chords they meet. While an instrument is being replaced its element has two tracks; the outgoing one is released once its last note has faded, or faded quickly if a third is needed.

One node listens to leads and bells for all the bands that make room for them. It hears them behind their equalizers and levels, so a silent element moves nothing, and the bands follow in the same control step. Instruments cannot listen: what an instrument should do for another element belongs on its element's bus.

Every element's bus has an equalizer that begins with a low cut, at least an octave below what the element plays. Its bands can move slowly along paths that follow from seed and time, take another place while the bass is switched on, and yield by a few decibels while leads or bells have energy in the same band. The composer sees none of this.

A glue holds the mix together, as the compressor on the mix of a console does: a little less gain for everything while the whole is loud. It is one compressor on the main mix, before the master. Stems are taken before it, so they are what each bus gives to the main mix. Its threshold follows the usual level of the last 20 seconds, so it takes back the same 2 to 3 dB however loud the listener wants the music. For that a node keeps the usual power of every bus before its level and multiplies it by the level as it is, so a slider moves the threshold at once and hardly moves the other elements. An element at 0 says nothing about how loud it will be. When it is switched on, its usual power is learned within its first seconds, as at the start of the music. In a pause the glue remembers what was usual before.

An instrument can drive each note into a soft curve that adds harmonics. It bends every note on its own, before they are added, because a curve on several notes makes tones between them, some low enough to beat with the bass.

Filtered waveforms go through a low-pass of four stages in a loop, as in early synthesizers, and each stage bends what it passes on. The harder they are driven into it, the rounder they get and the flatter its resonance. The envelope of the note comes after the filter, so a note keeps its color while it fades. What drive and filter take from the fundamental is predicted and made up for, so a note stays about as loud from dark to bright. The filter closes no further than an octave above the note, so that some of its harmonics stay. Velvet has a plain filter of two stages instead, which neither bends nor rings.

In a struck sound that curve is the pickup of an electric piano. Each partial is the speed of a tine, multiplied by the slope of a magnetic field where the tine is. The harder the stroke and the lower the key, the wider the tine swings, so strong notes get more harmonics, which fade before the note does. The keys differ slightly and always in the same way. A damper can fall on a released note. The whole sound can lean slowly from side to side: one side gets exactly what the other one loses, so that nothing moves on one speaker.

An instrument can play each note in unison: a main voice in the centre and two weaker, slightly detuned companions that lean to one side each. They come out over some seconds and go back again, counted from the start of the note. One speaker plays all three, so a partial never loses more than 3 dB there against two speakers, and still moves. Soft strings and Singing bowl have it.

A held sound made of sines can have breath: noise around the first four partials of each note, as wide and as bright as they are. It belongs to the note, so it follows the same envelope and goes through the same curve. Every note has noise of its own, because the same noise in two notes of a chord would add up. The partials can also be those of a pulse wave whose width moves slowly. While it moves, either the fundamental stays level, as a bass needs it, or the power of the whole, which keeps a chord equally loud.

A held sound made of sines can also be plucked. Its level then falls from the end of the attack on, where that of others goes on swelling after a quick attack, its partials start together, each fades at its own rate, and the finger adds noise that is gone after some hundredths of a second. This is not the method for struck sounds, because a bass note ends when it is released, sits in the middle, and can turn into the other plucked basses.

Noise that moves, like wind far away, changes its color and not its loudness, which stays in the listener's range. Every note of it and of tuned noise reads another part of the white noise, so two that overlap while one instrument replaces another are independent, like any two sounds.

A piano follows the physics of a real one. The contact of hammer and string is computed at every stroke, so a stronger one is brighter and not only louder. Its strings are stiff, which puts their partials a little above exact multiples, and its octaves are stretched to match. The strings of a key are tuned slightly apart and pull at one bridge, so a note fades quickly at first and slowly later. Knocks sound in a soundboard, and strings that nobody plays sound along. The pedal changes with the harmony.

Notes of different instruments sound together for a long time, so their harmonics have to agree. Held sounds made of sines move a harmonic onto the pitch of the nearest note where it would tremble with that note and lies within 20 cents. A harmonic that is farther away, or that lies on a note a semitone from another, cannot be moved. The weaker of two such tones in one instrument gives way for as long as the other sounds. A drone cannot hear the other elements, so its harmonics give way to the notes of the chord, and ringing tuned noise leaves two notes a semitone apart to the others in its lowest octave. Struck sounds do not do this: of their partials, only some that are no whole multiples move, to notes of the harmony. The bass is one player: each of its notes gives way to the next while that one begins. A short dip between them and a slight accent tell repeated notes apart. The notes of all other elements overlap.

When the music changes an instrument by itself, it goes towards a distant one in up to three steps, through instruments that the listener allows. Singing bowl weighs a third of the others whenever an instrument is chosen, so it is heard less often, but it plays if nothing else is allowed. A step leads to an instrument that resembles the present one, or across a bridge: a listed pair that different methods make and that sounds nearly the same.

A scene lists the instruments that it allows for every element, also for one that is off, so an instrument is heard only where a scene names it or the listener allows it. A scene change glides every control to the new scene's value and replaces the instruments it excludes. Cancelling glides back to the earlier values and brings back the instruments that were leaving.

**Session.** It owns the engine and everything about time: the control log, branches, snapshots, seeking, recording and export. For a seek it runs a second performer in the background until that one reaches the target, then fades between the two. While it plays, the music is written one block ahead of the sound, so what the listener changes applies 3 ms later than it could. Playback always comes first; seeks and exports use the time left over.

**Hosts.** In the browser, the session runs in a Web Worker about 200 ms ahead of the listener, hidden or not. The audio thread only plays finished blocks. Master volume and pause come after that buffer and act at once; other controls are heard about 200 ms later.

### Structure

| Location | Responsibility |
| --- | --- |
| `crates/engine` | `Composition`, which is the music without its sound, and modules `composer`, `instruments`, `scenes` (with the controls and their ranges) and `dsp`: filters, oscillators, envelopes and other building blocks of the instruments. The modules `effects` and `mixer` are those of an earlier way to make the sound, which nobody hears. They go in step 7 of [Soundscape on Tonemill](2026-12-27-soundscape-on-tonemill.md#build-order) |
| `crates/sound` | The performer, the graph with its equalizers, echoes, reverb and master, and Soundscape's own nodes |
| `crates/session` | Log, branches, snapshots, seek, playback state |
| `crates/export` | WAV, stem and MIDI writers |
| `crates/cli` | Command-line renderer |
| `crates/wasm` | Browser bindings |
| `web/audio` | Worker, player and browser storage |

### Boundaries

| Boundary | Contract |
| --- | --- |
| Composer to performer | Events carry exact times. The composer knows whether an element is switched on, so that the drone and bass can share the low range and bells and leads can take turns. It never sees levels, so moving a slider changes no notes. |
| Instrument | Receives notes, harmony and profile values. It allocates no memory while playing. Its state is in no history. |
| Page to session | One command per listener action in the feature set. An invalid command is refused with a reason and changes nothing. |
| Session to page | Notes, planned notes for the next 15 seconds (sent again when a control changes them), chords, element levels, control values, current temperature, the seek question, progress and errors. |
| Session to player | Audio blocks in order. If none is ready, the player outputs silence and reports the gap. |

The control log stores results, not button presses: "Less of that" is stored as the new level of the element it chose.

### Sound format

Time is counted in ticks of 1/48,000 second. The composer, the transport, the controls, snapshots and saved times know no other unit, and the music advances in blocks of 128 ticks. In `crates/sound`, Tonemill's unit of time takes over. The page plays one sample for each tick. Audio is 32-bit float; oscillator phase, and filter or feedback state that needs it, is 64-bit. Audio files are 24-bit. A recording longer than about four hours continues in a second file, because of the WAV size limit.

The engine can generate the sound at any whole rate from 8,000 to 192,000 Hz. A block then has as many samples as fall into its 128 ticks, and a note starts at the sample nearest to its tick, so the notes and their times are the same at every rate. From 44,100 Hz up the sound is the same too, within about 0.2 dB in every octave up to 16 kHz:

- Everything runs at this rate, reverb and echoes included. Instruments and effects compute their coefficients for it. Noise is shaped so that the filters behind it let the same through.
- Partials stop at 16 kHz, or at 45% of a lower rate, so that nothing folds back.
- The filter that bends takes several steps for each sample at a low rate, because it is less exact with longer steps.

A lower rate has no room for the highest sounds. In the two octaves below half the rate, waves behind an open filter are up to 3 dB too loud. Noise keeps its level there too.

What a rate above 48 kHz adds is only noise above 24 kHz, about 45 dB or more below the whole mix. The highest rate decides how much room a block takes; at four times as much, single precision no longer holds how little a slow filter changes from one sample to the next. In the browser the rate is always 48,000 Hz.

The page plays with a lighter reverb and saturation than files are made with, on the page as on the command line. A saved stretch therefore has the notes that were heard in a slightly different room. Only a recording is what was heard, sample by sample.

The command line offers all of these rates. MIDI and replay files are the same at every one, stems still add up to the main mix before the glue, and every file keeps its exact start and length. A long file is split after about two hours at 96 kHz and one at 192.

The master makes the mix 6 dB louder just before its limiter. The built-in scenes then come out at about -20 LUFS and do not reach the limiter. When many element sliders are far up, a gain ahead of the master makes room. It follows the sliders alone, never the music, so the limiter has next to nothing to do and nothing ducks. A slider that goes up always makes the mix louder. It moves the other elements by 1.3 dB at most through this gain and by 1.6 dB together with the glue, or by up to 2.4 dB for a few seconds. Stems are taken before the glue and the master, so their sum is about 6 dB below the mix file, or less when that gain makes room. They have the same start and length as the mix. MIDI files follow a gliding tempo, mark instrument changes with text, and write each pitch as the nearest standard note.

### History

A snapshot is the composer's state at one moment, from which the same music continues. It holds nothing of the sound, and takes about 3 KB in memory and 1 KB in storage. One is taken every 10 seconds and kept for an hour, for the current branch and the one before it. With two full branches, everything in the memory of the engine's Worker takes about 20 MB. Once a minute the history is saved in browser storage, in place of what was there, which is up to 0.6 MB. If storage is unavailable, seeking reaches back an hour as well, but the timeline is gone once the page is closed, and the page says so.

The size of a snapshot limits nothing. The shared echo reaches 2 seconds, enough for one beat at the slowest tempo; the long one reaches 32, four bars, in mono at a low sample rate.

Reopening the page is a seek to the moment that was saved last. Its silent run happens while the page is already there. If the listener presses play before it is over, the sound fades in as soon as it is. The page says that it is being prepared if that takes longer than 0.4 seconds. If the engine has been updated since, it could not read the history: the page keeps the scene and settings and starts a new timeline.

## Critical procedures

**The same music each time** (protects seeking, recording and export).

- Every musical decision is computed from the seed, element, time slot and purpose, never from a running random sequence. Moving one slider therefore does not reshuffle other elements.
- Musical decisions use whole-number arithmetic, so small rounding differences between processors never change a note.
- The next 15 seconds of harmony are fixed. Later harmony is planned again when a harmony control, the scene or the tempo changes.

**Seeking** (protects the promise that each choice sounds as labelled).

1. Fix the target when the listener asks, and keep playing. What leads there is kept until playback has moved, even if the answer takes longer than the hour reaches back.
2. If a control changed between the target and now, or a logged change is still waiting to be replayed, obtain a choice: from the listener, or "Replay my changes" when the tab is hidden.
3. Take the last snapshot at least 10 seconds before the target, or 40 if the long echo was still repeating at the last one before the target. If the music is younger than that, start at its beginning. A performer goes on from there out of silence: held notes start again, and an instrument that was turning into another one goes on with it.
4. Run silently to the target, with the logged changes, then fade over at most 4 seconds. For "Keep current settings", controls glide to today's values during that fade, and the instruments they exclude are released. The silent run lasts 10 to 20 seconds, or up to 50 for the long echo. At the target speed that takes up to 2.5 seconds, or 6.3. Drone, pads and tuned noise swell in their own way afterwards. Everything else sounds as before.
5. If playback is paused, do all of this but stay paused at the target.
6. After a hidden-tab seek, offer the other two choices until playback catches up with the point the seek started from. A late choice takes effect where playback is, without another jump. It uses the settings saved at the seek or at the target, except for controls changed since.

Each seek starts at most one new branch, so "Return to where I was" keeps working. It starts at the first departure from the log: the second or third choice, or a control changed during replay. A control change keeps the remaining logged changes, except those for that control.

An export renders the timeline as shown, which is always one branch. "As heard" goes to its start like a seek, so it has the notes and tails that were heard. "As a finished piece" begins there from silence: empty effects, long notes started again, and at the end no new notes until the output is nearly silent. Stems and MIDI follow the same choice, except that the notes of a finished piece end where they are released. A live recording captures what was heard, jumps included. A replay file holds the seed, the first settings, the whole control log of the timeline shown and the engine's version; the command line renders it again from the beginning.

**Saving** (protects against a crash leaving a snapshot without its log). Snapshots and logs are one record, which is written as a whole or not at all.

## Decisions

| Decision | Alternatives rejected | Reason |
| --- | --- | --- |
| Engine in a Worker, 200 ms ahead | Engine on the audio thread | Seeking, saving and planning can then never cause a dropout. Tested in Chromium without shared memory: no gaps at 50 to 200 ms. |
| Fixed buses with sends | Routing the listener can change | The scenes are balanced for one way through the graph. Feedback stays inside effects such as the echo |
| Low cuts on the element's bus | In the profile of each instrument | The composer decides how low an element plays, whatever its instrument. A change of instrument leaves the filter alone, so it cannot click |
| Reverb and echo shared by default | One per track | One shared effect saves computing time |
| Snapshots of the composer plus control log | Copies of the whole engine; keeping the audio | The owner accepts that held notes swell differently after a seek. A copy of the engine takes 1 MB, so an hour of them has to stay in storage. An hour of audio needs 1.4 GB and cannot be continued differently |
| "Keep current settings" takes effect at the target | Applying it 30 seconds earlier | Every branch then replays exactly, and one procedure serves all three choices. Echoes of the old settings fade within seconds. |

## Test plan

| Unit | Tests cover | Coverage target |
| --- | --- | --- |
| `engine/composer` | Shared harmony, register ownership, note fit with the next chord, key and mode permissions, change spacing, temperature leaving note count and tempo alone, at least 80% of the pairs of an element connected in up to three steps, as a mean over the elements, and at least 40% for each element that a scene turns on | 90% |
| `engine/instruments`, `engine/dsp` | Pitch, decay, silence after release, stability at extreme settings, equal loudness of the instruments of an element, even morphs, the difference between the two sides of a bridge, no allocation | 85% |
| `sound`, `engine/scenes` | Track replacement, sends, the reduction of the glue at every level and what it does to other elements, nothing below the low cut of an element, loudness of every scene, also at a low volume, the limiter at rest, repeats that never weaken their note, nothing late or refused, and no allocation in nodes | 90% |
| `session` | Branching, seek choices and late choices, invalid commands | 90% |
| `export` | Valid files read back by an independent reader; both ways to save, with notes crossing either end | 85% |

`cli`, `wasm` and `web/audio` are thin and are covered below, with only the page faked.

| Integration scenario | Proves |
| --- | --- |
| Seek to random moments, while an instrument turns into another, during a phrase of the long echo, after a cancelled scene change and after a second seek; compare events, and the level of every stem | The same music, in nearly the same sound |
| Reopen the page and press play at once, and after a while | Reopening |
| Render the same session natively and in WASM; notes match exactly, audio within an inaudible difference | One engine everywhere |
| Move each level; no notes change. Switch the bass off; the drone takes the low range | The composer knows no levels |
| Change scene during an instrument change, then cancel; seek while paused | Scene changes, track limits, paused work |
| Sum stems; compare with the main mix before the glue | Stems are complete |
| Search random pieces for the faults that were heard: tones that trill, drop, cancel in the echo or vanish in mono, bass notes that pile up, a pumping output. Play the passages in which they were heard. The faults that remain have limits of their own in `faults/fuzz.rs`, with what they are and why they stay | No fault that was heard comes back |
| Drive every page command in Chromium, Firefox and WebKit; close during a save; reopen after an engine update, also with the database of the first version | Page, player and storage contracts |
| Run the slowest seek, an export and a recording together during live playback; the player reports no gap | Playback comes first |
| Measure speed and slowest seek on every change | Performance targets |

**Manual checks:** the hidden-tab hour, and listening through whole work sessions.

## Build order

As in the [feature set](../feature-set.md#first-version-and-later), with one addition: a plain tone through session, Worker and player comes first, to check hidden tabs and media keys in Chrome.

## Out of scope

- The page's interface and code stack: a separate design.
- Stems from the page, and rain, surf and gongs: later versions.
- Sharing a session by link: updates to the engine would change the sound.
