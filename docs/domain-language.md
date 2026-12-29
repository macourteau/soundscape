# Domain language

## Branch

One line of played time. Changing a control after a seek starts a branch that shares the past with its parent.

## Composition

The music of a timeline without its sound: what the listener has set, where the music is, and what comes next. **Not:** a snapshot, which is a copy of it at one moment.

## Element

One of the kinds of sound a listener can turn up or down: noise, tuned noise, drone, pads, bass, bells, leads, percussion. **Not:** an instrument, which is one way of making an element's sound.

## Graph

The nodes that make the sound, and what leads from one to the next. **Not:** a picture of data.

## Harmonic plan

The current chord, the next chord and the times at which they change, shared by every melodic element.

## Instrument

A synthesis method with a profile (envelope, harmonics, motion, effect sends) that turns notes into sound.

## Node

One part of the graph, with inputs and outputs: an instrument, an effect or a mix.

## Performer

What turns the events and controls of the composer into notes, curves and edits for the graph. **Not:** the composer, which decides the notes.

## Replay file

The recipe of a whole timeline: seed, first settings and every change. The command line computes the music from it again. **Not:** a snapshot, which holds the composer's state at one moment, or a recording, which holds sound.

## Scene

A named value for every control, plus the instruments each element may use.

## Seek

Moving playback to an earlier moment.

## Snapshot

The composer's state at one moment, from which the same music continues.

## Stem

An audio file holding one element, or one shared effect, on its own.

## Tick

A 48,000th of a second, the unit in which all times are counted. **Not:** a sample, of which there are as many in a second as the sample rate says.

## Track

A node with one running instrument, and the gain behind it. An element has two tracks while one instrument replaces another. **Not:** a MIDI track, which holds all the notes of one element.

## Transport

The tempo and the position in bars and beats at one moment, shared by everything that keeps time. **Not:** the play and pause controls.
