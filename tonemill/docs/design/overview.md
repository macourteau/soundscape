# Tonemill, an audio core: overview

- **Status:** Draft
- **Date:** 2026-12-27

## Problem

Soundscape generates endless ambient music in a web page and in a command-line renderer. Both play through `crates/engine`, which mixes sound with music. Its mixer has a fixed set of tracks and buses in stereo, effects read chords and elements, bars have four beats, and reverb and echoes run at fixed inner rates. No other application can use it.

**Goals.** An audio core in which everything is a node in a graph, complete enough to build a digital audio workstation on, and Soundscape as its first application. Where the two do not fit, Soundscape changes.

**Done when**

- The core builds and passes its tests without the rest of the repository.
- Soundscape plays through it, with the same notes as commit 231e4e9 and fast enough for the page. The owner has listened to it. It can also play in 3/4, chosen by a control.
- Processor and memory alone limit the number of nodes, edges, sinks and channels.
- Every built-in node passes the conformance tests at every rate, layout and block size, in `f32` and in `f64`.
- The graph can be edited during playback without a click or a gap.

## Approach

![Components](diagrams/overview-components.svg)
(source: diagrams/overview-components.mmd)

**Graph.** Nodes have inputs and outputs for audio, CV or notes. Edges lead from an output to an input of the same kind, and each has a gain, which scales sound, a control value or the velocity of notes. An output can feed any number of edges, so a destination and a send are the same thing. An input takes one edge. A node type may have an input that repeats as often as needed, as a mix has.

**Audio and CV.** Audio has a value for every sample, CV one for every control step. Between the steps, CV moves in a straight line from the last value to the present one, so a live change is late by one step at most. Fast modulation uses audio inputs. Changing one kind into the other takes a node.

**Notes.** Instruments turn notes into sound. Other nodes take notes and give notes: they transpose, or repeat them as an echo does.

**Two sides.** The control side checks, allocates, logs and frees. The audio side only computes. The application calls each of them, on the threads it likes: the core starts none.

Part of Soundscape's mixer:

![Example](diagrams/overview-example.svg)
(source: diagrams/overview-example.mmd)

## Structure

The core is a Cargo workspace of its own in the folder `tonemill`, with its own documents, so that the folder can become a repository and its crates can be published.

| Location | Responsibility |
|---|---|
| `tonemill-core` | Time, signals, graph, parameters, state. No effects, no instruments, no file formats |
| `tonemill-nodes` | Built-in effects and instruments, and the tools they are made of, such as filters and the oversampler |
| `tonemill-files` | Audio and MIDI files, written from what is bounced. It begins with the writers of `crates/export` |
| `tonemill-conformance` | The tests for built-in nodes and those of others |
| `tonemill/docs` | Designs and glossary of the core |
| `.claude/agents` | Reviewers with one narrow subject each |
| `crates/engine` | Soundscape: composer, scenes, and the graph that they play |

Nothing in `tonemill` refers to anything outside it. `tonemill-core` depends on none of the other crates.

Each of these gets a design of its own, in this order.

| # | Sub-design | Charter | Status |
|---|---|---|---|
| 1 | Practices | Agents, lints, conformance tests, READMEs, logging | Not started |
| 2 | Time and signals | Clock, tempo, meter; sample types, rates, layouts, blocks, control steps | Not started |
| 3 | Graph | Node contract, edges, groups, schedule, latency, loops, edits, conditions | Not started |
| 4 | Parameters and CV | Units, descriptions, curves, how CV acts on a parameter | Not started |
| 5 | State and files | Snapshots, bouncing, audio and MIDI files | Not started |
| 6 | Effects | Delay, reverb, equalizer, dynamics, saturation, mix; the oversampler | Not started |
| 7 | Instruments | Notes, chords, voices, harmonics up to Nyquist | Not started |
| 8 | Soundscape | Its graph, the move onto the core, how much of its past it keeps, listening | Not started |

## Principles

The README of each folder in `tonemill` says what they mean there and names the check behind each one.

| Principle | Meaning | Enforced by |
|---|---|---|
| One result | The same build, graph, settings and input give the same samples, whatever the block size and the number of threads | Nodes get no clock, thread or random source; conformance tests |
| Real time | The audio side never allocates, frees, waits or logs, and nothing it is sent can make it panic | Allocation tests; random input; agent |
| Every rate | A node computes for the rate of the session. None has a fixed inner rate | Conformance tests from 8 to 192 kHz |
| Nyquist | Nodes that can produce sound up to Nyquist do, except for a narrow margin. Nothing folds back. Whatever creates new frequencies, effects included, does so in the shared oversampler | Conformance test for aliasing; agent |
| Typed | Parameters and CV have a unit, such as hertz, decibels or seconds | Compiler; refused edges |
| Open | A built-in node can do nothing that another author's cannot | `tonemill-nodes` is a crate of its own |
| Idiomatic Rust | In designs as well as in code. The core has no `unsafe` code of its own | Compiler; Clippy; agent |
| Fast | Data is laid out for vectors, and nodes share nothing, so that they can run side by side. Speed is measured | Speed comparison; agent |
| Tests with intent | High coverage, by tests of what is meant and not of how it is done. A branch without a testable intent is removed | Coverage; agent |
| Inspectable | What the control side decides and what the audio side reports is logged. Messages that do not help are removed | Agent |

## Boundaries and contracts

### Application and core

**Start.** The application gives the node types that graphs may name, the sample rate, the channel layout of the project, such as stereo or 5.1, the control step, the block size, a quality profile and whether nodes must be exact. Changing one means starting again. The sample type, `f32` or `f64`, is a type parameter. The control step is a power of two in samples, and a block a whole number of control steps.

**Graph and edits** are plain data. Nodes, edges and groups have ids, which are never sequential and unique among what is in the graph, and can carry a text in Markdown, which the core keeps and does not interpret. Edits that belong together are accepted or refused together, and count as accepted once they are sent. A refusal gives its reasons and leaves playback alone. Refused are unknown types, edges between different kinds or units, second edges into an input, loops without a loop delay, CV in a loop shorter than a control step, edits timed before one that was already sent and, on request, nodes that are not exact. An input without an edge hears nothing.

**Time.** Notes, values, curves and edits have a time and go through one queue. At the same time, they apply in the order in which they were sent. Notes and edits are exact to the sample. What comes too late applies at the next block, and the application learns the actual time. What is addressed to a node that is not there is dropped and reported.

**Withdrawing.** The application can take back an edit that still waits, together with all edits sent after it, which build on it. The core answers which of them had already applied. After that, an edit with an earlier time can be sent.

**Curves.** A parameter or the gain of an edge changes at once or along a curve: hold, linear, exponential, S-shaped or Bézier segments, sent once. Curves follow the control steps.

**Meter.** The numerator and the denominator are free, and a new meter begins on a bar line. A tempo counts quarter notes in every meter, and has no upper limit.

**Output.** There can be any number of sinks. A live sink fades in when it starts and out when it stops, so that it never clicks. Every output of every node can also be read or bounced: audio in its own layout, CV as mono, notes as MIDI. A bounce does not fade in, so that a first attack stays whole. The application decides where the end of a bounce is quiet enough to stop. Sound comes later by a latency that the core reports and that an edit can change.

**Quality profiles** group what trades fidelity for speed: oversampling, the shortest loop delay, the level below which a node may rest. *Render* is the reference and *draft* is faster. Applications can define others.

**Conditions** are data: loops that cost speed or that a profile changed, high latency, blocks that took too long, notes and values that found no node, nodes that started again from silence, values that are not numbers. They never stop playback. The core also logs through `tracing`.

### Core and node

**Declared once per type:** a permanent name, the inputs and outputs, the parameters with their units, and whether its state is *exact* or *settings only*. A node also reports its latency.

**Given for each block:** its inputs, its parameters, the place in time and bars, the rate, the quality profile, and chance that follows from the seed and its id. A node knows nothing else.

**CV on a parameter** either replaces its value, in the same unit, or moves around it. A signal without a unit, such as that of a slow oscillator, moves it by a depth set at the input.

**Layouts.** An audio input or output is mono, stereo or in the project's layout. Between different layouts, an edge converts by one fixed rule.

**Notes** carry an id, a pitch finer than semitones, a velocity and an end. The same edge carries the present chord and the next one.

**Rest.** A node says when it is silent and will stay so without input. The core then skips it. In render quality, silent means zero.

**Faults.** An output that is not a number is replaced by silence and reported, so that it cannot spread.

### Exact state

A snapshot holds the whole state of the core, with everything that was sent and still waits. The same build continues from it with the same samples. It can be taken during playback: the audio side copies its state between two blocks into memory that the control side prepared. Taking and restoring snapshots is a Cargo feature, which applications can leave out. Node types are written the same way with and without it. A node of the type *settings only* starts from silence, and a condition says so. Soundscape requires exact nodes, because seeking depends on it.

## Critical procedures

**Editing during playback** (protects playback without gaps, and one result).

![Edit](diagrams/overview-edit.svg)
(source: diagrams/overview-edit.mmd)

Preparing an edit and sending it are two calls, so that preparation can run on another thread and holds up no notes. Sending checks again whether the edit still fits, and refuses it if not. As edits apply in the order of sending, one that was sent always finds the graph it was made for.

**Order within a block** (protects latency and one result). A loop delay counts as two parts: it gives what it stored earlier, and takes in what comes back. So the graph can be sorted. Where paths meet, the earlier one is delayed to match the later one. Sums add in the order of the inputs. A loop runs in stretches no longer than its shortest delay, so its sound depends neither on the block nor on the control step. No latency is compensated inside a loop.

## Decisions

| Decision | Alternatives rejected | Reason |
|---|---|---|
| A general graph | Fixed channels, sends and master, as designed on 2026-12-26 | Other applications need other shapes, and routing, sends and sidechains become one concept |
| One edge per input, and inputs that repeat | Inputs that add up all their edges; mixes of a fixed size | What is summed stays visible, and a channel can be added to a running mix |
| The gain of an edge takes values and curves, and no CV | Only edits, or CV as well | A send is an edge. For CV there are gain nodes |
| One queue for everything that is sent | Notes past the edits | A note cannot overtake the edit that it needs |
| Edits in the order of their times, and withdrawing | Edits in any order | Waiting edits would have to be prepared again, and an accepted one could turn out not to fit |
| CV in control steps | CV for every sample | Slow control stays cheap, and fast modulation has audio inputs |
| Control steps and loop delays in samples | A control rate that follows the block, loops that are late by a block | The block size would change the sound |
| Instruments as single nodes | A graph for each note | Attacks are exact to the sample, and voices are computed together. A group copied for each note can be added |
| Nodes may be *settings only* | Only exact ones | Some nodes can never save what still sounds. Applications can insist |
| Floating point only | Whole-number samples for small processors | Every node would need a second algorithm. The graph only stores, adds and scales samples, so such nodes can be added |
| `tracing` for logs, `rtrb` for the queue between the sides | Our own | Applications know the first. The second saves `unsafe` code |
| A Rust API with plain data | Protocol buffers as the API or beside it | The compiler finds mistakes, and there are no project files yet |
| The whole core first, Soundscape afterwards | Moving Soundscape step by step | Faster, without adapters. An early slice shows whether the graph is fast enough |
| Own core | Firewheel, FunDSP, Tracktion | None continues exactly from a snapshot |

Smaller choices: [decisions file](overview.decisions.md).

## Test plan

Unit tests belong to the sub-designs. Nothing is faked in these scenarios.

| Scenario | Proves |
|---|---|
| Random valid graphs at several block sizes, with loops and all layouts | One result, order within a block |
| A sound cancels its delayed copy on every kind of path | Latency |
| Random edits during playback with notes that need them, also refused, late and withdrawn ones | No click, no gap, no allocation, state and order kept |
| A snapshot at a random moment, also during a fade, then the same samples | Exact state |
| Every registered node goes through the conformance tests, and its outputs are bounced | Node contract, principles, bouncing |
| A test node that breaks each rule in turn is caught, and each agent finds planted faults | The checks themselves |
| Code taken from `crates/engine` gives the same output as there, where its method stays | The move |
| 1,000 resting channel strips slow a playing graph by less than 10% | Rest, no limit |
| Soundscape against commit 231e4e9 | Same notes, enough speed |

**Manual.** The owner listens after steps 7 and 8.

## Build order

`crates/engine` and the page stay as they are until step 7.

0. The agents, the lints and the empty workspace.
1. `tonemill-core` with time, signals, graph, state and a few simple nodes, and `tonemill-conformance`.
2. Parameters, CV and curves.
3. An early slice: two instruments, a reverb and a glue, in the browser. The graph may take at most 10% longer than the same nodes called one after the other. Otherwise it is changed first.
4. The oversampler and the effects.
5. The instruments.
6. Bouncing and `tonemill-files`.
7. Soundscape plays through the core. What it replaces in `crates` is deleted.
8. Music in 3/4, with a control on the page.

## Out of scope

- Clips, recording, project files and undo, which belong to applications.
- Hosting plugins. The node contract leaves room for it.
- Several threads, and a graph for each note. Both can be added.
- A mixer view for Soundscape. The page has none, and its prototype is built again afterwards.
