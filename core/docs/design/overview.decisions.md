# Audio core overview: decisions taken without discussion

Where the owner decided, the row says so.

| # | Decision | By | Why |
|---|----------|----|-----|
| 1 | Three crates: `sound`, `sound-nodes`, `sound-conformance` | design, owner | Built-in nodes in a crate of their own can only use what others can, and the compiler checks it. `sound` is a working title |
| 2 | A block is a whole number of control steps, and nodes compute step by step | design | The samples are then the same at every block size |
| 3 | The control step is 32 samples at 44.1 and 48 kHz by default, and grows with the rate. Soundscape may keep 128 | design | 1,378 and 1,500 values a second. Powers of two fit common blocks and vectors. In today's engine, 64 instead of 128 samples cost 14% more |
| 4 | Audio, CV and notes never mix on an edge; conversion takes a node, also between units | design, owner | A mistake is refused, not heard |
| 5 | Between layouts, an edge converts by one fixed rule | design | Mono into stereo is needed everywhere, and a node for each would clutter graphs. The rule comes with sub-design 1 |
| 6 | An input without an edge gives no condition | design | It is common while a graph is being edited |
| 7 | A value that is not a number is replaced by silence and reported | design | One faulty node would otherwise silence the whole mix until the next start |
| 8 | A late edit applies at the next block, and the actual time is reported | design | Refusing it would make live edits unreliable |
| 9 | Chance follows from the seed and the id of the node | design | Adding a node changes no other |
| 10 | Notes and chords share an edge | design | Every instrument that follows the harmony also gets notes. An instrument that does not ignores them |
| 11 | The core's time unit is the flick, 1/705,600,000 s. Soundscape keeps its tick of 14,700 flicks | design | Exact at 44.1, 48, 88.2, 96, 176.4 and 192 kHz. A tick is four samples at 192 kHz |
| 12 | Rates from 8 to 192 kHz are tested. The core refuses none above that | design | Lows need `f64` state above 192 kHz |
| 13 | The limits of 10% for the slice and of 32 times real time for the page | design | 68 times real time on the development machine leaves room. 32 is the limit of the page's speed test |
| 14 | The design of 2026-12-26 stays, marked as superseded | owner | |
| 15 | Ids are random 64-bit numbers, written with 13 characters. An application may derive them from fixed names instead, as Soundscape does | design | A million of them have a chance of about one in 40 million to clash, and a clash is refused. Chance follows from the id, so the same seed needs the same ids |
| 16 | Fades at the start and the end last about 5 ms | design | A few samples can still click |
| 17 | Values below -300 dB become zero in every profile | design | As in today's engine: tiny numbers slow the processor sharply, and tails come to an end |
| 18 | The audio side puts log records of a fixed size into a queue, and the control side writes them. Records that find no room are counted | design | Writing a log can block |
| 19 | `core` is a workspace of its own, with its own lock file, lints and glossary, and the crates of Soundscape depend on it by path | design, owner | Moving it later means moving a folder, and `git subtree split` keeps the history. CI builds it alone, so a reference to the outside fails at once |
| 20 | CI checks that the crates could be published, and publishes nothing | design | A dependency or a missing field that prevents it shows at once |
| 21 | Agents live in `.claude/agents` of the repository, run on Sonnet, and on Opus where planted faults show that Sonnet misses them | design, owner | Agents are looked up from the folder in which a session starts |
| 22 | A bounce that the application stops early fades out | design | Its end would click otherwise |
| 23 | Notes that a node makes get ids that follow from the original note and the node | design | One result |
