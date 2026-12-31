# Soundscape on Tonemill

- **Status:** Approved
- **Date:** 2026-12-28
- **Smaller choices:** [decisions file](2026-12-27-soundscape-on-tonemill.decisions.md)

## Problem

`crates/engine` mixes sound with music. Its mixer has a fixed set of tracks and buses in stereo, effects read chords and elements, bars have four beats, and reverb and echoes run at fixed inner rates.

**Goals.** Soundscape plays through [Tonemill](https://github.com/tonemill-dev/tonemill), an audio engine in which everything is a node in a graph. Soundscape keeps the music, the graph that plays it, and the values of every sound. Where the two do not fit, Soundscape changes, because Tonemill is made for no single application.

**Done when**

- The owner has heard the whole sound on Tonemill and finds it good. It does not have to be the sound of before.
- The page plays at least 32 times faster than real time in WebAssembly on the development machine. That is the 8 times of the [sound engine](2026-12-23-sound-engine.md) on a machine slowed 4 times.
- Music can also be in 3/4, chosen by a control on the page.
- What Tonemill replaces is deleted from `crates`.

## Approach

The move goes in small steps, each compared with the sound before it. Comparing is the way to find mistakes. A difference that has a known cause and sounds at least as good may stay.

Soundscape's own instruments become one node type around the code they have today, so graph and mixer can move first. In a trial, all 59 gave the same samples as nodes as they do directly. They are exchanged for Tonemill's afterwards, a group at a time, until none is left. The held sounds (noise, tuned noise, drones, pads and most basses) move to Tonemill as three nodes that anybody can use, written from the code they have today. The performer derives the values of these nodes from the profile of the instrument, so its slow drift and its turn into another one go the same way. The others get values for nodes that Tonemill has. A group goes live when the owner likes it at least as much.

**Composer.** It writes events in blocks of 128 ticks and knows nothing of nodes. Its state is small, about 0.6 KB in the trial against 1.1 MB for that of the whole engine.

**Performer.** It turns events and controls into what Tonemill understands: notes, chords, curves for parameters, a transport, and edits of the graph when an instrument enters or leaves. It works ahead of the sound, because an edit needs a whole control step of notice.

**Graph.** It has the signal path of the sound engine: a node for each track, a mix for each bus with its effects behind it, sends to reverb and echoes, one main mix and the master.

**Glue.** One compressor on the main mix, ahead of the master, takes the place of a gain on every bus. Both do the same, because the gain is computed from the sum of all buses. The threshold follows the usual level of the music: with a fixed one the compressor does nothing at normal slider positions and ducks at high ones. A node of Soundscape's own measures the usual power of every bus before its level, multiplies it by the level as it is, and drives the threshold. In step 8 this node becomes a general one in Tonemill.

**Seeking.** History holds the state of the composer, not of the sound. For a seek, the music starts again some seconds before the target and plays silently up to it. Notes, chords and instruments are the same as before. Drone and pads start their held notes again, so they swell differently. In the trial everything else was close to the original after 10 silent seconds, except the long echo, which needs 40.

**Quality.** Tonemill's nodes read from a profile how much to spend on fidelity. The page plays with a profile of Soundscape's own: the faster way where a node has two, oversampling of at most twice the rate, and rest for nodes below -100 dB. Files are made with Tonemill's _render_ profile, on the page and on the command line. The page's reverb has 16 echo lines and that of files 32. With these savings the page takes about half the time that files take.

### Structure

| Location | Responsibility |
| --- | --- |
| `crates/engine` | Composer, scenes, harmony, transport, and the names of the instruments with the facts that the composer asks about them |
| `crates/sound` | The graph, the values of every instrument, the page's profile, and the performer |
| `crates/session`, `crates/export`, `crates/cli`, `crates/wasm` | As today, on the performer instead of the engine |
| `web/audio` | As today |

At the end, Soundscape defines no node types. Every instrument is a node of Tonemill with values from a table. What an instrument needs and Tonemill lacks is added there, as a node or a parameter that makes sense to anybody.

Until step 8 is done, there are three of its own. The _own instrument_ carries all 59 at first, and each one until its group is exchanged. The _usual level_ drives the glue. _Yielding_ hears how loud leads and bells are, and moves the gain of the bands that make room for them. All effects are Tonemill's: equalizer, reverb, delay, compressor, saturation and limiter. The ping-pong echo uses the delay with a width of 30%, once Tonemill's delay has a width.

### Boundaries

| Boundary | Contract |
| --- | --- |
| Composer to performer | Events with exact times, and controls. The composer never sees levels or nodes. Which instruments can turn into each other, and how long a note of one lasts, are facts in the engine and not questions to a node. |
| Performer to hosts | What the engine offers today: blocks of sound, their events, stems and the time. Session, export, command line and page do not see Tonemill's types. |
| Performer to Tonemill | The composer is always at least one whole control step of the session ahead of the step that is computed next. The lead is counted in steps, because a block is 128 ticks and a step 128 samples: at 44.1 kHz a block is shorter than a step, and at 8 kHz a step spans six blocks. No edit or note is late at any rate, and none is refused, except through a fault. The instruments that begin the music are in the graph when it starts, and a node that joins gets the present chord with it. |
| Own nodes, as long as there are any | They use Tonemill's public interface only. They read the time and never count steps, so they play the same at every sample rate. They allocate nothing while they compute, and their state can be serialized. |
| Composer's state | Everything that decides later notes, and what the graph needs to begin there: instruments, held notes, the progress of an instrument that is turning into another, controls on their way to a value, the tempo, and a phrase of the long echo that still repeats. No sound. |
| Version | One digest covers `crates/engine`, `crates/sound` and the version of Tonemill in the lock file. It names what made a replay file. A replay file of another version plays, with the warning that the music may differ. |

## What must hold

- **Same music each time.** In one version, the same seed and the same logged changes give the same notes, on every platform and after every seek. Between versions they may differ.
- **Order of the signal.** Sends and what effects listen to are taken before the glue. The returns of reverb and echoes get it. The gain that makes room, saturation and limiter come after it, in this order.
- **Stems** are what each bus gives to the main mix, and add up to it before the glue. The finished mix is a file of its own.
- **Echoes.** The first repeat is already darkened, and each later one is darker still. Tonemill's delay filters only what goes round its loop, so a high cut comes before it.
- **Page.** It registers only the node types it uses. The published program never holds both engines.

Three guides say when to look closer. None is a condition by itself:

- after a seek, the whole mix is more than 1 dB off on average over the first 10 seconds;
- the glue takes back less than 1.5 or more than 3 dB on average in a scene;
- the sum of the stems differs from the main mix before the glue by more than -120 dB.

## Critical procedures

**Seek** (protects the promise that the same music comes back). It replaces step 3 and the first half of step 4 of seeking in the sound engine. Choices, branches, fades and pausing stay as they are.

1. Take the last state of the composer that is at least 10 seconds before the target, or 40 while the long echo still repeats at the target. If the music is younger than that, start at its beginning.
2. Build the graph for that state and start held notes again.
3. Replay the logged changes and play silently up to the target.

States are taken every 10 seconds, so a silent run lasts 10 to 20 seconds, or up to 50 with the long echo. At 32 times real time that takes at most 0.7 seconds, or 1.6; on a laptop four times slower, 2.5 or 6.3.

**Reopening the page** (protects a listener who comes back). It is a seek to the moment that was saved last. The session starts while the page loads, as today, and the silent run happens then. It is mostly over before the listener presses play, without which browsers allow no sound. If play comes first, the sound fades in as soon as the run is done, over the usual 4 seconds.

If another version saved the history, the history is dropped, scene and settings are kept, and the page says so: "The saved timeline could not go on, so a new one begins with your settings."

**Change of an instrument** (protects held notes).

- If the composer turns one instrument into another that resembles it, and both are the same node type with the same settings, their values move over three minutes, the levels and ratios of single partials included. Held notes go along. A struck note keeps the partials it began with, and later ones begin with those of their moment. This is a morph as today.
- Otherwise the new one replaces the old one as dissimilar instruments do today: later notes go to the incoming node, earlier ones finish on the outgoing one, and pads hand over one voice at a time.

Which of the two applies is a fact in the engine. So exchanging an instrument for one of Tonemill's can turn some of its morphs into handovers. The owner is told so when they judge a group. Drones, pads, bells and plucked leads keep theirs: whatever tells two of them apart is a parameter in Tonemill, and not a setting.

**An instrument that goes or gets another name** (protects links and saved scenes). Neither has to survive step 8. The names and numbers of instruments may change, and nothing translates old ones. Where numbers in links are given to other instruments, links get another version, so that the page refuses an older one like any that it cannot read. A saved scene keeps its controls. For each element it allows those of its instruments that still exist, or the usual ones if none does: the page does not check this today, and the first group that drops a name adds it. Neither a link nor a scene may keep the page from starting or playing.

**Change of the meter** (protects bar lines and the numbers that chance depends on).

1. The meter is a control with a value in every scene, 4/4 in all of today's. A scene, link or replay file without a meter means 4/4. Links with another meter get a version of their own, so older ones stay valid.
2. The next 15 seconds of harmony are fixed. The chord after them begins the new meter, on a bar whose number is a multiple of 4, because no group of bars in the music is longer. Bars are counted from the beginning of the timeline and not from the change.
3. This can take up to 35 seconds and four bars. Until then the page shows beside the control that the change is waiting. Another choice in that time replaces the first.

Bass and percussion get patterns of their own for 3/4, which the owner judges by ear. MIDI files say where the meter changes.

**Change-over** (protects listeners, because every merge publishes the page). Until step 6, the graph is reachable only by a build flag of the page and an option of the command line. Page and command line change over in the same pull request, so that they never sound different from each other. After it, one release is made with today's engine still in the repository, so going back is one revert.

## Statements that stop being true

These files stay as they are until the step named, which corrects them in the same pull request. `AGENTS.md` and `docs/domain-language.md`, which it loads, change only with the owner's agreement.

| File | Statement | What becomes of it | Step |
| --- | --- | --- | --- |
| `AGENTS.md` | "All state that affects sound is in the snapshot." | All state that decides notes is in the composer's state | 2 |
| `AGENTS.md` | "Nothing allocates while playing." | Neither the composer nor a node allocates while it works. The performer may, when it sends something to the graph | 6 |
| `AGENTS.md` | The sound engine's design describes "the engine" | This design describes the sound; that one keeps music, session and hosts | 6 |
| `docs/domain-language.md` | Snapshot: "A complete copy of the engine's state at one moment, from which it continues exactly." | The composer's state, from which the same music continues | 2 |
| `docs/domain-language.md` | Track: "One running instrument with its own effects." | A node and the gain behind it. Terms to add: node, graph, performer | 6 |
| Sound engine, done when | "Playback continued from any snapshot is identical to uninterrupted playback" | The same notes, in a sound that may swell differently | 2 |
| Sound engine, boundaries | Instrument: "Its whole state is part of the snapshot"; effect: "the same state and memory rules" | The state of nodes is in no history | 2 |
| Sound engine, history | Snapshots of 1 MB, 5 minutes in memory, one a minute in storage, 90 and 180 MB, seeks of 9 seconds; the limit on long delays; 5 minutes without storage | One small state every 10 seconds for the whole hour, in memory too. Snapshot size limits nothing | 2 |
| Sound engine, seeking | "Restore the last snapshot before the target." | The procedure above | 2 |
| Sound engine, export | "'As heard' continues from a snapshot." | It continues from the composer's state, like a seek | 2 |
| Sound engine, decisions | "Snapshots plus control log"; the 375 KB that a delay adds to each snapshot | The composer's state plus the log; one shared echo saves computing time only | 2 |
| Sound engine, test plan | "Restore at random moments [...] compare samples"; snapshot size | Compare events | 2 |
| Sound engine, approach | Effect slots, connections in a table, an effect that "hears them in the same block"; the diagrams of components and signal path | A graph of nodes. One node listens for all bands that yield, and they react in the same control step | 6 |
| Sound engine, approach | The glue is "applied to each of them behind its level" and remembers what was usual | One compressor on the main mix | 6 |
| Sound engine, structure | `effects`, `mixer` and `dsp` in `crates/engine` | The table under "Structure" | 6, 7 |
| Sound engine, sound format | Ticks as the only unit; reverb and echoes "run at 48 kHz, between two converters" | Ticks for music, Tonemill's unit in `crates/sound`; full rate | 6 |
| Sound engine, approach | How filters, pickups, plucks and the piano work | Holds only for instruments that stay Soundscape's own | 8 |
| `docs/working-on-the-sound.md` | "Everything is in `crates/engine/src`." and the rows for `mixer/wiring.rs`, `mixer/glue.rs` and `effects/` | `crates/sound` for the graph and its values | 6 |
| `docs/working-on-the-sound.md` | "a snapshot takes the place of the engine three times" | A seek does | 2 |
| `docs/working-on-the-sound.md` | "all of its state fits into the snapshot" | Dropped | 2 |
| `docs/working-on-the-sound.md` | "any instrument can turn into another one without a jump" | Those of one node type with the same settings | 8 |
| `docs/feature-set.md` | As heard: "exactly what played, including earlier notes and tails" | The same notes and tails. Long held sounds may swell differently. A recording holds exactly what was heard | 2 |
| `docs/feature-set.md` | The questions to prove early on exact replay, memory and seek times | Answered by this design | 2 |
| `docs/feature-set.md` | "Similar instruments **morph** from one to the other over a few minutes." and "A note that is held through a morph goes along with it" | Only instruments of one node type with the same settings morph. Others hand over | 8 |
| Page | The message that without storage "you can go back 5 minutes" | An hour, for as long as the page stays open | 2 |

## Decisions

| Decision | Alternatives rejected | Reason |
| --- | --- | --- |
| Move graph and mixer first, with today's instruments as nodes | Exchange instruments and mixer together | Nearly every difference can then be traced to one effect. If all changed at once, only the ear could compare |
| Seek from the composer's state and a silent run | Snapshots of all nodes | The owner accepts that held notes swell differently. Snapshots would take up to 8 MB each at the full rate, and Tonemill does not have them yet. They can be added later, because own nodes keep a state that can be serialized and a stored moment can hold more than the composer's |
| Seeking changes while today's engine still plays | Change it together with the graph | The owner can judge this difference alone, and it needs nothing from Tonemill |
| One compressor for the glue | A gain on each bus, as today | Built as in any console. The gain on each bus was there for the stems, which are taken before the glue |
| Threshold driven by a node that knows the usual level | A fixed threshold; one that follows the measured mix | The glue is then equally gentle at every volume, and a slider hardly moves the other elements. A measured mix would lag behind a slider by seconds |
| A quality profile of Soundscape's own for the page | _Render_ everywhere; Tonemill's _draft_ | The page has to be fast and files need not be. A profile of its own can change with what the page needs |
| Files with _render_, also from the page | The page's profile | A file is kept, and making it can take longer |
| The page keeps its speed, and may grow in size | A limit on size; a lower speed | The owner accepts the size if it cannot be lowered. Slow playing would make seeks slower and leave older laptops without reserve |
| Morph only within one node type, otherwise hand over | Fade between two nodes over three minutes; exchange whole families together | For three minutes, two instruments would play every note against each other. Whole families would tie the choice of one instrument to that of all its neighbors |
| No node types of Soundscape's own | Keep the own instrument for what Tonemill lacks | What is missing is useful to others too, and then it is maintained in one place |
| Held sounds move to Tonemill as nodes written from today's code | Tonemill's synthesizer | Pads would cost three to five times as much, chords would tremble, and most morphs would be lost |
| Bells and plucked leads on Tonemill's `struck`, once its partials are parameters and settle on the notes of the chord | Partials as a setting, so that these instruments hand over | The owner wants to keep the slow change |
| The node that measures the usual level becomes a general one in Tonemill | The performer computes the threshold; Tonemill's follower on the mix | Computed from a fixed power for each element, the glue is off by up to 4 dB when few elements play. The same drum kit is 17 dB louder with one pattern than with another. A follower lags behind a slider |
| Names, links and saved scenes may stop fitting | Aliases, old numbers and translations | The page is young, and each of them would cost code in every group |

## Test plan

- **Kept as they are:** tests of the composer, scenes, session and export, and all tests in the browser.
- **Moved to the graph before anything is exchanged:** the search for faults that were heard, with its fixed passages; loudness of scenes; the limiter at rest; echoes that never weaken their note; tones that hold their level on one speaker; sample rates; no allocation in nodes.
- **Deleted with their code:** unit tests of today's effects, mixer and building blocks.

| Scenario | Proves |
| --- | --- |
| Each own instrument as a node and directly, with the same events | The node adds no fault |
| An hour of every scene with changes of instruments, scene and tempo, at 44.1 and 48 kHz and at 8 kHz, the lowest rate; no late or refused edit or note | The performer keeps its lead |
| Seek to random moments, also during a morph and a phrase of the long echo; compare events | Seeking |
| Reopen the page and press play at once, and after a while; reopen a history of another version | Reopening |
| Change a file in `crates/sound`, or Tonemill's version, and read an older replay file | It plays with the warning |
| Stems add up to the main mix before the glue | Stems are complete |
| From 4/4 to 3/4 and back, also with a change of tempo, a seek and a second choice while one waits | Bars, groups and drums fit; no group number comes twice |
| Speed and size of the page's program, on every change | 32 times real time; growth is seen when it happens |

**By ear, in short sessions:** a few seeks at step 2, the whole sound before step 6, each group of instruments at step 8, and 3/4 at step 9.

## Build order

Steps 1 and 2 need nothing from Tonemill. Steps 3 to 5 change nothing that a listener hears.

1. **Music without sound.** The composer runs, and its state is stored and restored, without a mixer. _Done when_ today's engine is built on it, digests of events and sound are the same as before, and the state continues with the same events, also from the middle of a morph or a phrase of the long echo.
2. **Seeking from the composer's state,** with today's engine. _Done when_ seeks, exports and reopening go through it, history reaches back an hour with a state every 10 seconds, a history of another version is dropped with the message, and the owner has heard a few seeks.
3. **Own instruments as nodes** in `crates/sound`, with the performer. _Needs_ Tonemill to line up paths of different latency. _Done when_ every instrument sounds as it does directly, and the test of the performer's lead passes at its three rates.
4. **The mixer as a graph,** one kind of effect at a time, the reverb last. _Needs_ the width of the ping-pong echo. _Done when_ the points under "What must hold" are tested, all moved tests pass at every sample rate that the command line offers, and each stem has been compared with today's and its differences explained.
5. **Stems and exports** from the graph, with _render_. _Done when_ stems add up, and every file starts at the same moment and has the same length as today, with the latency of its profile taken off.
6. **Change-over** of page and command line. _Needs_ cheaper effects in Tonemill, and a reverb with a lighter way for the page's profile: with those of today the page would reach about 23 times real time, by the sum of its parts. _Done when_ the page plays at 32 times or more with its own profile, the version covers graph and Tonemill, all browser tests pass in the three browsers, the size of the program is written down, and the owner has heard the whole sound and finds it good.
7. **Deletion** of today's mixer, effects and what only they use, after one release. _Done when_ nothing in `crates` does what a node of Tonemill does, except in Soundscape's own instruments.
8. **Exchange of instruments** and of the other own nodes, in the groups below. Each is a pull request that goes live by itself, passes the search for faults without a new kind of fault, and keeps the page at 32 times or more. _Done when_ `crates` defines no node type, the owner has decided on every group, what was replaced is deleted, and the feature set says which instruments morph.

   | Group | What | Tonemill needs before | What the owner hears |
   | --- | --- | --- | --- |
   | 1 | The usual level moves to Tonemill | A node that knows the usual level of a mix | Nothing |
   | 2 | A compressor listens to leads and bells and moves the bands that yield, and _yielding_ goes | A limit for the reduction and a high cut for the sidechain in the compressor; an equalizer that costs less while one band moves | Nothing |
   | 3 | Held sounds, 32 instruments | Nodes for noise, tuned noise and partials | Nothing intended. They are compared with today's code before that is deleted |
   | 4 | Gliding leads and two basses on the synthesizer, 6 instruments | Nothing | Small differences |
   | 5 | Bells and plucked leads on `struck`, 12 instruments | Partials as parameters, partials that settle on the notes of the chord, a high cut that also acts on notes that ring | Small differences |
   | 6 | Percussion on the drum kit, 6 kits | A sound that swells until its note ends, for the reversed cymbal; less computing time | New kits, as soft as today's |
   | 7 | The two pianos | A piano that costs much less in the page's profile. Until then today's two stay | Another piano |
   | 8 | The electric piano, and the own instrument goes | An electric piano made from today's | A close relative |

   Group 1 can start after step 7. Groups 4 to 7 do not depend on each other, and group 2 can wait without holding up the rest.

9. **Bars of three beats.** It needs step 1 only and can come at any time after it. _Done when_ a control on the page chooses 3/4 and shows a change that waits, and the owner has heard drums, bass and echoes in it.

Step 3 can begin beside step 2. Step 5 can begin as soon as the buses of step 4 stand.

## Open

- **How much of the size can be saved.** With the graph, the page's program takes 2.9 MB instead of 0.84, or 0.83 MB instead of 0.28 as it is sent. The names of its functions, which make reports of errors readable, are 0.33 MB of that, or 0.04. A smaller core is Tonemill's work.

## Out of scope

- A mixer view. The page has none, and it is discussed again after the move.
- Exact snapshots of the sound. The way to them stays open.
- Computing on several threads. If cheaper effects do not bring the page to 32 times real time, this is the next step. Threads need shared memory, which browsers allow only with headers that GitHub Pages cannot send. A service worker can add them, and could keep the page for use offline as well. Compiled Rust needs an unfinished part of the compiler for it.
