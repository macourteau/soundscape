# Soundscape on Tonemill: smaller choices

"Engine 225" is row 225 of the sound engine's [decisions file](2026-12-23-sound-engine.decisions.md), "core 41" row 41 of the audio core's [decisions file](2026-12-26-audio-core.decisions.md). "Study" is a trial in scratch programs with the composer's real events.

| # | Decision | By | Why |
| --- | --- | --- | --- |
| 1 | `crates/sound` depends on `crates/engine`, not the other way round | design | The composer and its tests then build without Tonemill |
| 2 | Own instruments stay in `crates/engine` | design | The composer asks how long their notes last, and scenes name them. Dividing these facts from the sound would touch all 59 for no gain |
| 3 | The part that plays events is called the performer | design | "Player" is the page's audio player, and "engine" would mean three things |
| 4 | A tick is 14,700 of Tonemill's units of time. The control step is 128 samples at every rate | study | Steps of 32 samples took a third to a half more time |
| 5 | Ids of nodes follow from fixed names: the element and how many tracks it has had | design | Chance in Tonemill follows from the seed and the id, so the same seed gives the same sound |
| 6 | Tempo is sent once a block while it glides | study | Tonemill then has the same tempo and position as the composer |
| 7 | Slow movement of equalizers, levels and sends is sent as curves | design | They follow from seed and time, which the performer knows. No node of its own is needed |
| 8 | An own instrument rests when it is silent | study | It saves time. Its phases stand still at rest. One that comes back can have another waveform than one that never rested, at the same level, so the test against the direct instrument keeps it awake |
| 9 | The core's clock begins at 0 after each seek, and own nodes get the time at which it began | study | A core cannot start at another time. Drift and noise follow from absolute time. If Tonemill offers a start time, this goes |
| 10 | A note that gives way to one on another track is ended by the performer | design | A node cannot reach the notes of another one |
| 11 | No node for the bass in mono | design | Basses play in the middle, and pads and drones get narrower towards the bass by themselves (engine 138). The tests on one speaker tell if that is not enough |
| 12 | What a low cut beside the bass takes in loudness, 0.2 to 2.6 dB, is made up for in the level of the element | design | Pads do not step back when a bass comes in, and no node is needed for it |
| 13 | The delays hold the longest echo at the slowest tempo | design | No echo then has to change its note value |
| 14 | The glue keeps its ratio of 1.5, its times, its low cut of 100 Hz for what it hears, and a make-up gain of 2.6 dB. Detector, release in pauses and lack of a limit on the reduction are Tonemill's | engine 225, study | The owner chose the values by ear. With them, Tonemill's compressor took back 0.2 to 0.5 dB less than today, and at most 4.5 dB |
| 15 | The usual level stops its memory in a pause | engine 228 | Otherwise the first note after a pause is pushed down |
| 16 | Stems get the glue through a gain driven by the compressor's reduction | study | The sum was right to -85 dB. A second compressor for each stem reaches -143 dB and costs a compressor each |
| 17 | The page's profile begins with the values of Tonemill's _draft_ | study | The study's figures for speed were taken with them. With _render_, a graph like the page's took about a third more time. Below -100 dB today's tracks end too |
| 18 | The page builds its own list of node types | study | All of Tonemill's types together add about 0.8 MB |
| 19 | Every whole rate from 8,000 to 192,000 Hz stays on offer. If a node cannot do one, the owner decides | design | The feature set promises them, and the study ran at 48 kHz only |
| 20 | Whether Slow analogue and Low tines stay is decided at step 8. Tonemill gets no version of them | design | Slow analogue was made to sound nearly like Velvet, and an electric piano played low is close to Low tines |
| 21 | Tonemill's version is one commit or release. Raising it is a pull request of its own, compared like any change of the sound | design | A difference then has one cause |
| 22 | The version for replay files includes the graph from step 6 on | design | Before that, the graph plays for nobody but its authors |
| 23 | The page goes on using the digest of its own program to recognize a saved history | design | It covers everything in it already |
| 24 | A beat of the tempo is a quarter note in every meter | core 38 | Two meanings of "beat" would appear wherever something is sequenced |
| 25 | A meter begins with a chord, on a bar that is a multiple of 4 | core 41 | Turns of bells and leads are groups of 4 bars, patterns of 2, and the numbers of groups go into the hashes |
| 26 | The long echo needs no rule of its own in 3/4 | audio core | A repeat between two short echoes would cancel tones that are tuned to them. A bar of three quarters is three quarter echoes, or four dotted eighths |
| 27 | In 3/4, four bars hold the longest figure of bells and leads, so figures stay as they are | core 55 | A figure is up to 12 quarters long |
| 28 | Links that name a meter get version 3 | core 56 | A link lists every control |
| 29 | An own node cuts its sound where a block of the music begins, as well as at notes | step 3 | Levels go in a straight line from one cut to the next. At 8 kHz a control step lasts six blocks, and the sound would change with the rate |
| 30 | An event is sent for the sample on which the engine plays it. A node gets the tick nearest to that sample | step 3 | The sound then starts where it does today at every rate. At 48 kHz the tick is exact, at others it is at most one sample off, because sample and tick are both rounded |
| 31 | The type of the own node, not its settings, holds the seed's chance and the moment at which the clock begins | step 3 | They are the same for all nodes of a graph. Tonemill lets a type hold what its nodes share |
| 32 | A note that gives way to one on another track (10) is ended at the highest release velocity. All others end at half | step 3 | A note that gives way falls much faster than a released one, and Tonemill's notes have nothing else that says so. It falls as fast as if the other one began in its own instrument, where the mixer goes by the attack of the one that begins. In the worst of 90 pairs of basses, Velvet and then Sub, the sound is 7 dB lower for about 60 ms, within the dip that is there anyway |
| 33 | The performer tells own nodes which short echo is in use, 5 seconds after the change | step 3 | Their notes are tuned to its repeats, as they are today from the middle of the 20 seconds in which the sends move |
| 34 | An outgoing node is removed 45 seconds after its last note has faded by the engine's rule, which is when it is no longer in the way of others. A test holds every instrument to that | step 3 | The performer does not ask nodes, so it cannot know when one is silent. A silent node rests and costs next to nothing |
| 35 | Changes apply to the first block that is not written, so they are heard one to two control steps later than in the engine: 3 ms at 48 kHz, up to 35 ms at 8 kHz | step 3 | The composer has to be ahead |
| 36 | What Tonemill refuses or finds late is kept by the performer as text, up to 16 at a time, for hosts to ask for | step 3 | Hosts do not see Tonemill's types, and a fault must not be silent |
| 37 | The dependency on Tonemill names a commit in `Cargo.toml` and is raised by hand | step 3 | Dependabot moves no commit that a manifest names, and raising it is a comparison (21). There is no release yet |
| 38 | A node takes brightness, and how far it has turned into another instrument, once for each control step, as they are at its end | step 3 | A listener cannot tell: an electric piano on its way to another one differs by -45 dB at 48 kHz and -39 dB at 8 kHz, all others by less. Everything else is the same to the last bit at 48 kHz and to -90 dB at other rates |
| 39 | Levels and what moves slowly (7) are computed for every block, and the core is told of a value when it has moved by more than 0.04 dB. Only fades and the way from one instrument to another are curves | step 4 | One way for sliders, glides and slow movement. A curve would have to be taken back when a control changes |
| 40 | Behind its level, the bus of an element is a node of its own | step 4 | The main mix, stems and whatever listens to an element then read the same sound, and the level is in one place |
| 41 | A band that makes room for leads and bells has its threshold at -42 dB, a ratio of 2 and a range of 3 dB | step 4 | Tonemill's bands react by a ratio, today's between two levels. With these values both begin to yield at the same level, have yielded half at the same one, and yield 3 dB at most. In between they are less than 0.5 dB apart |
