# Domain language of Tonemill

## Bounce
Rendering any output of a node to a file: audio, CV or notes.

## Condition
Something the core reports about its graph or its speed, such as a loop that costs much or a block that took too long. It never stops playback.
**Not:** an error, with which the core refuses something.

## Control step
The time between two values of a CV signal: 32 samples at 48 kHz unless the application chooses otherwise.

## Curve
A change of a parameter, or of the gain of an edge, over time, made of segments with a shape, such as linear or exponential.

## CV
A signal that steers a parameter, with a unit, one value for every control step and a straight line between them.
**Not:** audio, which has a value for every sample.

## Edge
The way from an output of one node to an input of another, with a gain.

## Flick
A 705,600,000th of a second, the unit of time of the core. The common sample rates all divide it evenly.

## Group
A graph that is used as one node, with chosen inputs, outputs and parameters.

## Layout
The channels that sound is made of. An application chooses one for its project, such as stereo or 5.1, and each audio input or output is mono, stereo or in the layout of the project.
**Not:** the arrangement of something on a screen.

## Loop delay
The node through which a graph may lead back into itself. It delays by one sample or more.
**Not:** an echo, whose feedback stays inside the node.

## Node
One unit of the graph, such as an instrument, an effect, a mix or a sink. It has inputs and outputs.

## Quality profile
Named settings that trade fidelity for speed, such as how far nodes oversample. Draft and render are built in.

## Sink
A node through which sound leaves the graph, for example to the speakers.

## Snapshot
A complete copy of the state of the core at one moment, from which it continues.

## Transport
The tempo, the meter and the position in bars and beats at one moment.
**Not:** the play and pause controls.
