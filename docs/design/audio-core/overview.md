# Audio core: overview

- **Status:** Draft
- **Date:** 2026-12-27

## Problem

`crates/engine` mixes sound with music. Its mixer has a fixed set of tracks and buses in stereo, effects read chords and elements, bars have four beats, and reverb and echoes run at fixed inner rates. None of it can serve another application, and each change to the mix is a change to the engine.

**Goals.** An audio core in which everything is a node in a graph, complete enough to build a digital audio workstation on, and Soundscape as its first application.

**Done when**

- The core builds and passes its tests without knowing elements, scenes, the composer or the listener's controls.
- Soundscape plays through it, with the same notes as commit 231e4e9. Where a step is not meant to change the sound, it is perceptually identical. Where one is, the owner has listened.
- Processor and memory alone limit the number of nodes, edges, sinks and channels.
- Every built-in node passes the shared tests at every rate, layout and block size, in `f32` and in `f64`.
- The graph can be edited during playback without a click or a gap.
- Before its sound changes, Soundscape is at most 10% slower than commit 231e4e9. After that it stays above the 32 times real time that the page needs.

## Approach

![Components](diagrams/overview-components.svg)
(source: diagrams/overview-components.mmd)

**Graph.** Nodes have inputs and outputs for audio, CV or notes. Edges lead from an output to an input of the same kind, and each has a gain, which scales sound, a control value or the velocity of notes. An output can feed any number of edges, so a destination and a send are the same thing. An input takes one edge, and a mix node, with as many inputs as are needed, joins several. A group is taken apart before playing and costs nothing.

**Audio and CV.** Audio has a value for every sample. CV has one for every control step, 1,000 a second unless the application chooses otherwise, and moves in a straight line between them. Fast modulation uses audio inputs. Changing one kind into the other takes a node.

**Two sides.** The control side checks, allocates and frees. The audio side only computes. What they exchange is prepared completely before the audio side sees it.

**Instruments** are single nodes that manage their own voices, so an attack is exact to the sample whatever the control step is.

This is how a small part of Soundscape's mixer looks as a graph:

![Example](diagrams/overview-example.svg)
(source: diagrams/overview-example.mmd)

## Structure

| Crate | Responsibility |
|---|---|
| `crates/sound` | The core: time, signals, graph, parameters, state. It contains no effect and no instrument |
| `crates/sound-nodes` | Built-in effects and instruments, and the tools they are made of, such as filters and the oversampler. It uses only what any author of nodes can use |
| `crates/sound-testing` | The shared tests, for built-in nodes and those of others |
| `crates/engine` | Soundscape: composer, scenes, and the graph that they play |

`sound` depends on no other crate of the workspace, `sound-nodes` only on `sound`.

Each row below gets a design of its own, in this order.

| # | Sub-design | Charter | Status |
|---|---|---|---|
| 1 | Time and signals | Clock, tempo, meter; sample type, rates, layouts, blocks, control steps | Not started |
| 2 | Graph | Node contract, edges, groups, schedule, latency, loops, edits, conditions | Not started |
| 3 | Parameters and CV | Descriptions, units, timed changes, how CV acts on a parameter | Not started |
| 4 | Practices | How each principle below is enforced: types, lints, shared tests, READMEs | Not started |
| 5 | Effects | Delay, reverb, equalizer, dynamics, saturation, mix; the oversampler | Not started |
| 6 | Instruments | Notes, chords, voices, harmonics up to Nyquist | Not started |
| 7 | State and bouncing | Snapshots, bounced outputs, audio and MIDI files | Not started |
| 8 | Soundscape | Its graph, the move onto the core, history of snapshots, listening | Not started |

## Principles

They hold in every crate of the core. The README of each folder says what they mean there and names the check behind each one.

| Principle | Meaning | Enforced by |
|---|---|---|
| One result | The same build, graph, settings and input give the same samples, whatever the block size and the number of threads | Nodes get no clock, thread or random source; shared tests |
| Real time | The audio side never allocates, waits or panics | Lints; tests that count allocations |
| Every rate | A node computes for the rate of the session. None has a fixed inner rate | Shared tests from 8 to 192 kHz |
| Nyquist | Nodes that can produce sound up to Nyquist do, except for a narrow margin. Nothing folds back. Whatever creates new frequencies does so in the shared oversampler | Shared aliasing test |
| Plain units | Parameters and CV are in hertz, decibels, seconds and the like | Descriptions are required |
| Open | A built-in node can do nothing that another author's cannot | `sound-nodes` is a crate of its own |

## Boundaries and contracts

### Application and core

**Start.** The application gives the sample rate, the project's layout, the block size, the control rate, the quality and whether nodes must be exact. Changing one means starting again. The sample type is chosen when the program is compiled. A block is a whole number of control steps.

**Graph and edits** are plain data. The application gives every node an id, which is never used for another one. Edits that belong together are accepted or refused together. A refusal gives its reasons and leaves playback alone. Unknown types, edges between different kinds, second edges into an input, loops without a loop delay and, on request, nodes that are not exact are refused. An input without an edge hears nothing, even one that its node needs in order to be of use.

**Time.** Everything the application sends has a time, exact to the sample. Things with the same time apply in the order in which they were sent.

**Meter.** The numerator and the denominator are free, and a new meter begins on a bar line. A tempo counts quarter notes in every meter, and has no upper limit.

**Output.** There can be any number of sinks. Every output of every node can also be read or bounced: audio in its own layout, CV as mono, notes as MIDI. Sound for a time comes later by a latency that the core reports and that an edit can change.

**Quality.** *Render* is the reference. *Draft* may oversample less and make very short loop delays longer. It reports each loop it changed.

**Conditions** are data, not log lines: loops that cost speed or were changed, high latency, blocks that took too long, nodes that started again from silence, values that are not numbers. They never stop playback.

### Core and node

**Declared once per type:** a permanent name, the inputs and outputs, the parameters, and whether its state is *exact* or *settings only*. A node also says how late its output is with its present settings.

**Given for each block:** its inputs, its parameters, the place in time and bars, the rate, the quality, and chance that follows from the seed and its id. A node knows nothing else, so it needs nothing from other nodes except through edges.

**Layouts.** An audio input or output is mono, stereo or the project's. Between different layouts, an edge converts by one fixed rule.

**Notes** carry an id, a pitch finer than semitones, a velocity and an end. The same edge carries the present chord and the next one, because some instruments follow the harmony while a note sounds.

**Rest.** A node says when it is silent and will stay so without input. The core then skips it.

**Faults.** An output that is not a number is replaced by silence and reported, so that it cannot spread.

### Exact state

A snapshot holds the whole state of the core. The same build continues from it with the same samples. A node of the type *settings only* starts from silence, and a condition says so. Soundscape requires exact nodes, because seeking depends on it.

## Critical procedures

**Editing during playback** (protects playback without gaps, and one result).

![Edit](diagrams/overview-edit.svg)
(source: diagrams/overview-edit.mmd)

If the time has passed when the edit is ready, it applies at the next block and the application learns the actual time, so that a replay can use it. When the core renders faster or slower than real time, it waits instead.

**Order within a block** (protects latency and one result). A loop delay counts as two parts: it gives what it stored earlier, and takes in what comes back. Without that edge the graph has no loops, so it can be sorted. Where paths meet, the earlier one is delayed to match the later one. Sums add in the order of the inputs. A loop runs in stretches no longer than its shortest delay, so its sound depends neither on the block nor on the control step. No latency is compensated inside a loop.

## Decisions

| Decision | Alternatives rejected | Reason |
|---|---|---|
| A general graph | Fixed channels, sends and master, as designed on 2026-12-26 | Other applications need other shapes, and routing, sends and sidechains become one concept |
| One edge per input, and mix nodes | Inputs that add up all their edges | What is summed, and how loud, stays visible |
| CV in control steps | CV for every sample | Slow control stays cheap, and fast modulation has audio inputs |
| Loops through a node with a delay in samples | Loops that are late by a block | The sound would depend on the block size |
| Instruments as single nodes | A graph for each note | Voices are computed together, which is much faster. A group copied for each note can be added |
| Nodes may be *settings only* | Only exact ones | Some nodes can never save what still sounds. Applications that need it can insist |
| Open node types | A closed list | Other projects need nodes of their own |
| A Rust API with plain data | Protocol buffers as the API or beside it | The compiler finds mistakes, and there are no project files yet |
| Own core | Firewheel, FunDSP, Tracktion | None continues exactly from a snapshot |

Smaller choices are in the [decisions file](overview.decisions.md).

## Test plan

Unit tests and their targets belong to the sub-designs. These scenarios cover the contracts between components. Nothing is faked in them.

| Scenario | Proves |
|---|---|
| Random valid graphs at several block sizes, with loops and all layouts | One result, order within a block |
| A sound cancels its delayed copy on every kind of path | Latency |
| Random edits during playback, also refused ones and late ones | No click, no gap, no allocation, state kept |
| A snapshot at a random moment, also during a fade, then the same samples | Exact state |
| The same graph in `f32` and `f64`, and at rates from 8 to 192 kHz | Rates, sample type |
| Every node that is registered goes through the shared tests | Node contract, principles |
| A test node that breaks each rule in turn is caught | The shared tests themselves |
| Every output bounced, and compared with what was heard | Bouncing |
| 1,000 resting channel strips beside Soundscape, which slow it by less than 10% | Rest, no limit |
| Soundscape against commit 231e4e9: notes, sound and speed | The move |

**Manual.** The owner listens once to the steps that change the sound.

## Build order

Soundscape works after every step, and each effect and instrument exists only once at any time.

1. `sound` with time, signals, graph and a few simple nodes, and `sound-testing`. Soundscape does not use them yet.
2. Parameters and CV.
3. Effects move to `sound-nodes`, then instruments. Today's mixer calls them there. The sound stays as it is.
4. Snapshots and bouncing.
5. Soundscape's mixer becomes a graph, and the old one is deleted. The sound stays as it is.
6. Reverb and echoes at the session's rate, harmonics up to Nyquist, and the oversampler. The owner listens.
7. Music in 3/4, with a control on the page. The owner listens.

## Out of scope

- Clips, recording, project files, undo and automation curves: they belong to applications, which send timed changes.
- Hosting plugins. The node contract leaves room for it.
- Several threads. Nodes share nothing and sums have a fixed order, so they can be added without changing a node.
- A graph for each note.
- The mixer view, which is built again on the finished core.
