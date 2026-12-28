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
| 8 | An own instrument rests when it is silent | study | It saves time. Its phases stand still at rest, so the test against the direct instrument keeps it awake |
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
