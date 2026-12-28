# Audio core

- **Status:** Superseded by [Soundscape on Tonemill](2026-12-27-soundscape-on-tonemill.md). Steps 1 to 3 of its build order are built. What still holds: "Changing the meter", as the way to do what that design asks for, and the levels of comparison in the test plan.
- **Date:** 2026-12-26

## Problem

`crates/engine` mixes sound (instruments, effects, mixer) and music (composer, scenes, harmony). Sound code reads chords, elements and the state of the composer's echoes through one struct, `Music`. There are exactly 8 elements and 4 effect buses, a bar has exactly 4 beats, and the routing is a static table.

**Goals.** An audio core as in a digital audio workstation: any number of tracks, every sample rate, a transport with time signatures, instruments and effects that describe themselves.

**Done when**

- `crates/sound` builds and passes its tests without knowing elements, scenes, composer or listener controls.
- Only processor and memory limit the number of tracks. A hundred more that are silent slow Soundscape by less than 10%.
- 3/4, 7/8 and 5/4, and changes between them, are exact to the tick.
- The composer writes the same events as commit 5a7c91e, and the result is perceptually identical to it, as the [test plan](#test-plan) defines.
- Two runs of a build, and one that continues from a snapshot, give the same samples.
- No step makes the WASM engine more than 2% slower than the step before, and steps 4 to 11 together cost at most 3%. After step 12 it runs at 60 times real time, where it had 47.5.

## Approach

![Parts](diagrams/2026-12-26-audio-core-parts.svg) (source: diagrams/2026-12-26-audio-core-parts.mmd)

We cut where `Engine::render` has written the events and the mixer plays them, and leave the synthesis as it is.

**Core.** `crates/sound` plays a _project_: channels, sends, sidechains and a master, given as data and built once. A _channel_ has effects, a fader, sends and an output. A _track_ is a channel with an instrument. A running instrument is a _layer_. A track has more than one while old notes ring out after a change of instrument.

**Application.** `crates/engine` keeps its name, public interface and musical decisions. One module, the _console_, builds the project and, for every block, turns levels into lanes and events into commands.

**Three things cross the border.**

1. The project, once.
2. _Lanes_: numbers that move, such as a fader or the brightness. The application gives each a value per block, and the core draws a line to it.
3. _Commands_ with exact ticks: notes, instruments, sends, and the _tones_, which are the chord track of the core.

A frequency per note would not do instead of the tones: tuned noise, the piano and the drones follow the chord while a note sounds, and struck sounds look ahead to the next one.

**Sleep.** With every element at 0, the engine still takes 43% of its full time. So every effect has to say whether it holds any sound, and a channel that hears and holds nothing is skipped.

## Structure

| Location | Responsibility |
| --- | --- |
| `sound/time`, `transport`, `audio` | Ticks, tempo, positions, meter; rate, blocks, gains |
| `sound/chance`, `pitch` | Seeded movement; pitches, chords, tuning, tones |
| `sound/parameter` | What a parameter is, and how it is read |
| `sound/dsp`, `instruments`, `effects` | As today, with the 59 instruments and their profiles |
| `sound/mixer` | Project, channels, tracks and layers, lanes, glue, sleep |
| `sound/watch` | Reads channels and layers for a mixer view: values, meters, spectra |
| `sound/testing` | Signals and measurements for tests, behind the feature `testing` |
| `engine/element` | Also which instruments an element has, and which of them lead to each other |
| `engine/console` | The project of Soundscape (`mixer/wiring.rs` today), its lanes, events to commands, and the past and future of the mixer view |

The rest of `engine` stays. `sound` depends on no other crate of the workspace. `session`, `export`, `cli` and `wasm` go on using `engine`, which passes on the types of `sound` and its feature `typescript`. The page keeps its types until there is a control for the meter.

## Boundaries

| Boundary | Contract |
| --- | --- |
| Composer to console | Today's events. The composer never sees levels. |
| Console to mixer | Lanes and commands of one block, in order of time. |
| Mixer to instrument | Notes, profile, the moment and the tones. No element, no scene. |
| Mixer to effect | Sound, the moment and an optional sidechain. No tones. |
| Latency | The output for a tick comes a fixed number of samples late, known when the project is built. |
| Mixer to viewer | Each channel's sound ahead of the effects, behind them and behind the fader. Each layer's instrument, morph, fade and profile. The glue. Reading changes nothing. |

The signatures below are a sketch and have not been compiled.

```rust
// The project hands out ids, which are only indices.
pub struct ChannelId(u32);
pub struct LaneId(u32);
pub enum Level { Fixed(f32), Lane(LaneId) }

pub struct ChannelSettings {
    pub track: Option<TrackSettings>,
    pub effects: Vec<SlotSettings>,
    pub fader: Level,
    pub output: Output,                // master or another channel
}
pub struct TrackSettings {
    pub stream: u64,                   // seeds what moves by itself
    pub brightness: Level,
    pub one_player: bool,              // each note ends the one before
    pub sends: Vec<TrackSend>,         // taken before the effects
}
pub struct TrackSend { pub to: ChannelId, pub share: Share, pub level: Level, pub open: f32 }
pub enum Share { Reverb, Echo }        // which amount of the profile goes there

impl Project {
    pub fn lane(&mut self, start: f32) -> LaneId;
    pub fn channel(&mut self, settings: ChannelSettings) -> ChannelId;
    pub fn send(&mut self, from: ChannelId, to: ChannelId, level: Level); // behind the fader
    pub fn listen(&mut self, slot: (ChannelId, usize), to: ChannelId);    // a sidechain
    pub fn glue(&mut self, settings: GlueSettings, members: Vec<ChannelId>);
    pub fn master(&mut self, trim: Level, effects: Vec<SlotSettings>);
}

// The mixer. Serde writes all of it.
impl Mixer {
    pub fn new(project: Project, seed: u32, start: Transport, rate: Rate) -> Result<Self, ProjectError>;
    pub fn lanes_mut(&mut self) -> &mut Lanes;   // values at the end of the block
    pub fn render(&mut self, now: Transport, commands: &[Timed<Command>]) -> &StereoBlock;
    pub fn stages(&self, channel: ChannelId) -> [&StereoBlock; 3];   // the last one is its stem
    pub fn layers(&self, track: ChannelId) -> &[Layer];
}

pub struct NoteId(u32);                // unique in the whole mixer and the whole timeline
pub enum Command {
    Instrument { track: ChannelId, instrument: InstrumentId, change: Change },
    NoteOn { track: ChannelId, id: NoteId, pitch: Pitch, velocity: Velocity },
    NoteOff { track: ChannelId, id: NoteId },
    Tones(Tones),
    Send { track: ChannelId, send: usize, open: f32, notes: Notes },
    Phrase { channel: ChannelId, repeats: Option<Repeats> },   // the long echo
}
pub enum Change { ForNewNotes, Morph { ticks: u64 } }
pub enum Notes { New, Playing, All }   // Playing: the layer that gets new notes

// What sound code sees. `rate` is that of the block passed with it.
pub struct Now<'a> { pub rate: Rate, pub transport: Transport, pub chance: Chance, pub lanes: &'a Lanes }
pub struct Tones {
    pub tuning: Tuning, pub key: PitchClass,
    pub chord: Chord, pub ends: SampleTime, pub next: Chord,
    pub in_step_with: Option<NoteValue>,   // tones make whole cycles in this length
}
pub trait Instrument {
    fn note_on(&mut self, note: Note, profile: &Profile, now: &Now<'_>, tones: &Tones);
    fn note_off(&mut self, id: NoteId);
    fn give_way(&mut self, seconds: f32) {}
    fn render(&mut self, profile: &Profile, now: &Now<'_>, tones: &Tones, out: StereoMut<'_>);
    fn is_silent(&self) -> bool;
    fn settings(&self) -> &'static [Setting];
}
pub trait Effect {
    fn process(&mut self, now: &Now<'_>, sidechain: Option<&StereoBlock>, sound: &mut StereoBlock);
    fn is_resting(&self) -> bool;          // no default: every author has to decide
    fn skip(&mut self, now: &Now<'_>);     // a block passes unheard
}
impl EffectSettings {                      // `None`: only what follows without sound
    pub fn tell(&self, running: Option<&AnyEffect>, now: &Now<'_>, to: &mut dyn Watcher);
}
```

- `Send` replaces the gate of the long echo, the end of a phrase, and the method by which drums open the echoes. With `New`, notes that already ring keep what they had, so the next one gets a layer of its own. Drums use `Playing`, so a kit that rings out keeps its share.
- `one_player` is the dip and the accent of today's bass. It needs the attack of the running instrument.
- The number of channels is fixed when a mixer is built.

## Transport and time signatures

```rust
pub struct Position(u64);                  // 2,880,000,000 units per quarter note, as today
pub struct Meter { beats: u8, unit: u8 }   // 1 to 32 beats; a unit is 1, 2, 4, 8, 16 or 32
pub struct Section { from: Position, bar: u32, meter: Meter }   // from the start of that bar
pub struct Transport { time: SampleTime, position: Position, tempo: Tempo, section: Section }

impl Section {
    pub fn then(self, bar: u32, meter: Meter) -> Self;          // the section after this one
    pub fn bar_and_beat(self, at: Position) -> BarAndBeat;
    pub fn group(self, bars: u32, at: Position) -> Group;       // its number and its start
    pub fn phase(self, bars: u32, at: Position) -> f64;
    pub fn next_bar(self, multiple_of: u32, at: Position) -> Position;
}
impl Transport {
    pub fn enter(self, section: Section) -> Self;
    pub fn time_of(self, position: Position, target: Tempo) -> SampleTime;   // as today
    pub fn position_at(self, time: SampleTime, target: Tempo) -> Position;
}
```

A tempo in thousandths of a beat per minute advances exactly that many units per tick, so positions have no rounding at any tempo or meter. A beat of the tempo is always a quarter note, as in CLAP and Ardour. A bar lasts `beats * 4 / unit` quarters.

A meter changes only on a bar line. The transport knows the present section. Bars are counted from the start of the timeline, so no group number comes twice, and slow movements go on smoothly. In 4/4 all numbers stay as they are.

The core accepts 15 to 300 beats a minute, Soundscape's controls 30 to 120. An echo whose interval does not fit its memory takes a shorter one, as today.

**In Soundscape** the meter is a wish like the key, 4/4 by default. Each chord of the harmonic plan carries its section. A new meter begins with a chord, on a bar whose number is a multiple of 4. That is the longest group that the music is written in, so none is cut.

The long echo may only use a distance that is within a third of an interval of the short echo from a whole number of them, as all distances in 4/4 are. One bar of 7/8 is 3.5 quarters: its repeat would cancel tones that are tuned to the steady echo.

Patterns of bass and percussion are tables for 4/4. Another meter gets its own, which the owner judges by ear, and the control offers only meters that have them.

## Sample rates

Any whole rate from 8,000 to 192,000 Hz, as today. Instruments, filters and dynamics compute their numbers for the rate. An effect declares the rate it runs at: the session's, or that of the clock.

Reverb and echoes declare the clock, 48 kHz. They keep little above 4.5 and 2.5 kHz, and run at 24 and 8 kHz inside even in a session at 48. At another rate the reverb would be tuned differently, and their memory, 1.07 MB in every snapshot, would grow to 4.3 MB at 192 kHz.

One such effect puts its whole chain at that rate, with its sidechains and `Now.rate`. A dry share there would lose what lies above 20 kHz, so these effects belong on a channel of their own that tracks send to, as in Soundscape.

"Renders correctly at each rate" therefore means what the ear gets: from 44.1 kHz up, the same within about 0.2 dB in every octave up to 16 kHz.

## Parameters

```rust
pub struct Parameter { pub id: &'static str, pub name: &'static str, pub unit: Unit,
                       pub range: [f32; 2], pub scale: Scale }
pub enum Scale { Line, Ratio }
pub struct Setting { pub is: Parameter, pub of: fn(&mut Profile) -> &mut f32 }

pub trait Watcher { fn value(&mut self, part: u8, of: &'static Parameter, reading: Reading); /* devices, layers, meters */ }
pub enum Reading { Fixed(f32), Moving { set: f32, heard: Option<f32>, reach: [f32; 2] } }
```

Values are in plain units: hertz, decibels, seconds. Their address is channel, slot, part and id, where the part is the band of an equalizer. An editor will need one more command, which sets the value at an address.

`Setting` serves the mixer view and `Profile::blend`, which takes from it whether a setting moves by a line or by a ratio.

The view shows the present, the past and the next 15 seconds. So the settings of an effect tell its values, with a running effect or without, as on the branch `mixer-view`. What only the sound can say is then `None`. The console tells what the long echo repeats, because it decides that.

The project and each instrument are described once. A track has a fixed number of places for layers, each with room for every setting that can move, so numbers keep their order while layers come and go. Names, units and ranges move from `catalogue.ts` into the core. Plain sentences and names of channels stay with the application.

## Snapshots

A snapshot stays the engine written by serde, for the same build only. The mixer writes its channels, settings and lanes, so restoring needs no project.

The core promises that its state is complete, Soundscape that it stays below 1,490,000 bytes. The largest mixer has 36,087 to spare at 192 kHz, and ids and lanes should take a few hundred. An echo therefore has the length of its memory in its settings, 2 and 1.5 seconds. Taken from the slowest tempo of the core, as today, the second would grow by 48,000 bytes.

The digest in `crates/session/build.rs`, which names the engine's version, must read `crates/sound` too, or old replay files would count as current.

## Critical procedures

**One block** (protects "same sound").

1. The console reads the levels, sets all lanes and writes the commands. Notes hear the short echo that was chosen in the block before, so the console sends that choice one block later.
2. Tracks render, split at each tick that has a command.
3. Channels run in their fixed order: tracks and inputs, effects, fader, sends. Then come the glue, the sum, the gain ahead of the master, and the master.

**Building a project** (protects against allocation while playing). `Mixer::new` refuses loops and unknown ids, sorts the channels, computes latencies and reserves five layers per track.

**Sleep** (protects exact replay). An effect rests once what it holds is exactly silent. The proof, such as a count of silent frames, is part of its state. `skip` moves on what depends on time, such as the place in an echo's memory. An equalizer rests only when it has stopped yielding.

**Changing the meter** (protects bar lines and the numbers that chance depends on).

1. The plan is made anew behind the chords that are fixed for the next 15 seconds. The last of these ends soon, on a bar that is a multiple of 4, and the next one carries the new section. Later wishes move chord and section together.
2. A section begins at its position, not at the time of its chord: a fixed chord keeps its time when the tempo changes.
3. In the block that holds that position, the composer enters the section, writes the event `Meter` at the first tick of the bar, then the notes. `Engine::write` and `Preview::advance` get the new transport from one function.

**Chance** (protects phases, noise and drift). Slow movements follow from the seed, the `stream` of a track and absolute time. Phases follow from the note id, the stream or absolute time, and noise from the note id and absolute time alone. Two notes with one id would play the same noise, 6 dB louder instead of 3, so ids are unique across tracks. Channel ids are never hashed, so adding a track changes no other. `stream` is the element's present number. No step changes these.

## Decisions

| Decision | Alternatives rejected | Reason |
| --- | --- | --- |
| Own core, cut out of the present engine | Firewheel, FunDSP and others | None can continue exactly from a snapshot, and all would change an approved sound |
| One kind of channel, with or without an instrument | Tracks that play into separate buses | A track then has effects and a fader of its own, as in every workstation, and one id serves all |
| The core handles layers | The application does | It would have to ask what still sounds |
| Untangle first, move files last | New crate first | Each step stays a small change in known files. The price: until step 11 no compiler guards the border |

Smaller choices are in the [decisions file](2026-12-26-audio-core.decisions.md).

## Test plan

**Perceptually identical** has three levels. Every step says which one it needs.

| Level | Meaning | For |
| --- | --- | --- |
| exact | same samples, all stems | moved code |
| follows | in every third octave of every 85 ms the difference is at least 30 dB below the stem | faster arithmetic |
| listened | the owner compares blind | anything else |

The gate of a step compares it with the step before.

1. _Digests._ A small example prints a hash per minute of events, output, mix and stems: six scenes, 15 minutes each, at 8,000, 44,100, 48,000 and 192,000 Hz, with a change of scene, a change of instrument and a restored snapshot. Events are equal in every step, sound in every exact one. Trials with shorter renders, or at 48 kHz only, missed faults.
2. _Same sound._ A step that follows passes `same_sound.py` over the 57 pieces at 48 kHz and a third of them at 44.1 and 96. It is also compared with the last sound that the owner approved, so that small differences cannot add up. The tool judges phases and noise poorly, so no step may redraw them.
3. All tests. The fault search also hears clicks, which the tool does not test.

**Speed.** Old and new WASM run in turns, compared by processor time, once with Everyday and once with every element off.

**Where tests go.** About 300 of the 450 unit tests go to `sound`: all of `dsp` and `effects`, most of `instruments`, and those of the mixer that know no element. The fault search and all integration tests stay.

| New test in `sound` | Proves |
| --- | --- |
| 1, 8 and 100 tracks; stems add up | No limit, right order |
| A sound cancels its delayed copy through every path | Latency |
| Commands on their sample at 8,000, 11,111, 44,100 and 192,000 Hz. Every effect in a chain at the clock's rate, at 8,000 and 192,000 Hz | Rates |
| Tones, and noise over minutes, at 44,100, 96,000 and 192,000 Hz: each octave up to 16 kHz within 0.2 dB of 48,000 | Rates |
| Two tracks of noise add up by power | Note ids |
| 3/4, 7/8 and 5/4 with changes between them, there and back | Transport |
| Restore at random moments, also asleep; every effect with and without sleep; no allocation | Snapshots, sleep |
| Every address once, every value within its range, the same without a running effect | Descriptions |

`engine` adds two: moving every level changes lanes and no command, and from 4/4 to 3/4 and back no group number comes twice.

The tests that guard the mixer do not change together with it: in steps 7 and 8 only their helpers do, and step 10 rewrites them and nothing else.

## Build order

Every step is one pull request that leaves everything working. They follow each other, but 1 to 3 do not wait for 0, 3 can run beside 2, and 12, 13 and 15 beside each other. Step 0 waits until the owner has seen the view. The steps are merged in four groups, 1 to 3, 4 to 9, 10 and 11, and 12 to 15, each group within a short time, because every version of the engine starts returning listeners on a new timeline.

| # | Step | Sound |
| --- | --- | --- |
| 0 | Merge the mixer view, engine and page, behind its hidden corner | exact |
| 1 | Guards: digests, the same-sound tool in `tools/`, the comparison of speed | none |
| 2 | Cheap speed: sums, peaks, effects in place with an optional sidechain | exact |
| 3 | Equalizer with two samples per step, resonators with vectors | follows; risk: clicks when a band moves |
| 4 | Effects get `Now`, whose first lane is the bass. The mixer tells the long echo directly when a phrase begins and ends | exact |
| 5 | `Parameter`, `Setting` and addresses, used by the view and by `blend` | exact |
| 6 | Instruments get `Now` and `Tones`. Elements become streams, settings and a table in `element` | exact |
| 7 | Project, channel ids, the other lanes. Layers lose their unused effects | exact; risk: order of sums |
| 8 | Console and commands | exact |
| 9 | Split the viewer: readings go by channel, past and future go to the console. No element is left in the mixer | exact |
| 10 | Rewrite the mixer's tests for plain projects | none |
| 11 | Move the files to `crates/sound` in three pull requests: `time` to `dsp` with `testing`, digest and `typescript`; instruments and effects; mixer, viewer and guides | exact; risk: speed, if a call is no longer inlined |
| 12 | Sleep | follows |
| 13 | Meter and sections in the core | exact |
| 14 | Composer, events, MIDI and fault search ask the section for bars. Only tests can choose another meter | exact in 4/4 |
| 15 | Echoes get the length of their memory, the core tempos from 15 to 300 | exact |
| 16 | The first other meter: its patterns and the control. Each further one is a step like this | new music, listened |

An experiment with steps 2 and 3 and a resting short echo took the engine from 47.5 to 66 times real time. The two alone were not measured. If they give little, the rest of the short echo moves up behind step 3.

Step 11 also updates the [sound engine](2026-12-23-sound-engine.md) design, `docs/working-on-the-sound.md` and the [domain language](../domain-language.md), with channel, track, layer, lane and meter.

## Out of scope

- Plugins, audio clips, more than two channels of sound.
- Adding channels or connections while playing, and routing by the listener.
- Editing from the page, a tempo map, automation curves, parameter values per sample.

## For the owner

Which meter comes first in step 16, and does a scene or a control choose it? A change takes up to 35 seconds and four bars to begin. Recommended: 3/4, as a control with a value in every scene. No earlier step depends on the answer.
