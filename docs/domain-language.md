# Domain language

## Bounce
Rendering any output of a node to a file: audio, CV or notes.

## Branch
One line of played time. Changing a control after a seek starts a branch that shares the past with its parent.

## Condition
Something the core reports about its graph or its speed, such as a loop that costs much or a block that took too long. It never stops playback.
**Not:** an error, with which the core refuses something.

## Control step
The time between two values of a CV signal, a thousandth of a second unless the application chooses otherwise.

## CV
A signal that steers a parameter, with one value for every control step and a straight line between them.
**Not:** audio, which has a value for every sample.

## Edge
The way from an output of one node to an input of another, with a gain.

## Element
One of the kinds of sound a listener can turn up or down: noise, tuned noise, drone, pads, bass, bells, leads, percussion.
**Not:** an instrument, which is one way of making an element's sound.

## Flick
A 705,600,000th of a second, the unit of time of the core. The common sample rates all divide it evenly.
**Not:** a tick, the unit of Soundscape, which is 14,700 flicks.

## Group
A graph that is used as one node, with chosen inputs, outputs and parameters.

## Harmonic plan
The current chord, the next chord and the times at which they change, shared by every melodic element.

## Instrument
A synthesis method with a profile (envelope, harmonics, motion, effect sends) that turns notes into sound.

## Layout
The channels of an audio input or output: mono, stereo or the project's.

## Loop delay
The node through which a graph may lead back into itself. It delays by one sample or more.
**Not:** an echo, whose feedback stays inside the node.

## Node
One unit of the graph, such as an instrument, an effect, a mix or a sink. It has inputs and outputs.

## Replay file
The recipe of a whole timeline: seed, first settings and every change. The command line computes the music from it again.
**Not:** a snapshot, which holds the engine's state at one moment, or a recording, which holds sound.

## Scene
A named value for every control, plus the instruments each element may use.

## Seek
Moving playback to an earlier moment.

## Sink
A node through which sound leaves the graph, for example to the speakers.

## Snapshot
A complete copy of the engine's state at one moment, from which it continues exactly.

## Stem
An audio file holding one element, or one shared effect, on its own.

## Tick
A 48,000th of a second, the unit in which Soundscape counts all times.
**Not:** a sample, of which there are as many in a second as the sample rate says.

## Track
One running instrument with its own effects. An element has two tracks while one instrument replaces another.
**Not:** a MIDI track, which holds all the notes of one element.

## Transport
The tempo and the position in bars and beats at one moment, shared by everything that keeps time.
**Not:** the play and pause controls.
