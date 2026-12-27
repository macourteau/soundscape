# Audio core overview: decisions taken without discussion

Where the owner decided, the row says so.

| # | Decision | By | Why |
|---|----------|----|-----|
| 1 | Four crates: `tonemill-core`, `tonemill-nodes`, `tonemill-files`, `tonemill-conformance`. The name is the owner's | design, owner | Built-in nodes in a crate of their own can only use what others can, and the compiler checks it. Whoever writes no files needs no file formats |
| 2 | A block is a whole number of control steps, and nodes compute step by step | design | The samples are then the same at every block size |
| 3 | The control step is 32 samples at 44.1 and 48 kHz by default, and grows with the rate. Soundscape may keep 128 | design | 1,378 and 1,500 values a second. Powers of two fit common blocks and vectors. In today's engine, 64 instead of 128 samples cost 14% more |
| 4 | Audio, CV and notes never mix on an edge; conversion takes a node, also between units | design, owner | A mistake is refused, not heard |
| 5 | Between layouts, an edge converts by one fixed rule | design | Mono into stereo is needed everywhere, and a node for each would clutter graphs. The rule comes with sub-design 1 |
| 6 | An input without an edge gives no condition | design | It is common while a graph is being edited |
| 7 | A value that is not a number is replaced by silence and reported | design | One faulty node would otherwise silence the whole mix until the next start |
| 8 | Whatever is late applies at the next block, and the actual time is reported | design, owner | Refusing it would make live playing unreliable |
| 9 | Chance follows from the seed and the id of the node | design | Adding a node changes no other |
| 10 | Notes and chords share an edge | design | Every instrument that follows the harmony also gets notes. An instrument that does not ignores them |
| 11 | The core's time unit is the flick, 1/705,600,000 s. Soundscape keeps its tick of 14,700 flicks | design | Exact at 44.1, 48, 88.2, 96, 176.4 and 192 kHz. A tick is four samples at 192 kHz |
| 12 | Rates from 8 to 192 kHz are tested. The core refuses none above that | design | Lows need `f64` state above 192 kHz |
| 13 | The graph of the early slice may cost 10% more than the same nodes without it. The total speed is reported beside it | design, review, owner | Compared with today's engine, a reverb at full rate would count against the graph |
| 14 | The design of 2026-12-26 stays, marked as superseded | owner | |
| 15 | Ids are random 64-bit numbers, written with 13 characters. The application supplies the random number, or derives ids from fixed names, as Soundscape does. An id may return once its node is gone | design, review, owner | A million of them have a chance of about one in 40 million to clash, and a clash is refused. Chance follows from the id, so the same seed needs the same ids, and an undone deletion sounds as before. Random numbers need a different source in each browser and system |
| 16 | Fades at the start and the end last about 5 ms | design | A few samples can still click |
| 17 | Values below -300 dB become zero in every profile | design | As in today's engine: tiny numbers slow the processor sharply, and tails come to an end |
| 18 | The audio side puts log records of a fixed size into a queue, and the control side writes them. Records that find no room are counted | design | Writing a log can block |
| 19 | `tonemill` is a workspace of its own, with its own lock file, lints, build flags and glossary, and the crates of Soundscape depend on it by path | design, owner | Moving it later means moving a folder, and `git subtree split` keeps the history. CI builds a copy of the folder outside the repository, so a reference to the outside fails at once |
| 20 | CI checks that the crates could be published, and publishes nothing | design | A dependency or a missing field that prevents it shows at once |
| 21 | Agents live in `.claude/agents` of the repository, run on Sonnet, and on Opus where planted faults show that Sonnet misses them | design, owner | Agents are looked up from the folder in which a session starts |
| 22 | A bounce that the application stops early fades out | design | Its end would click otherwise |
| 23 | Notes that a node makes get ids that follow from the original note and the node | design | One result |
| 24 | Taking and restoring snapshots is the feature `snapshots`, on by default. Node types describe their state in any case | owner, design | Features add up across a build. If the contract changed with the feature, one crate that switches it on would break the nodes of another |
| 25 | The history of Soundscape is decided in its own design. It adapts to the size of the snapshots | owner | At full rate they may take up to 8 MB. The core is not made for one application |
| 26 | What repeats, such as the inputs of a mix, is declared by the type, and edges name the place | design, review, owner | Adding a channel is then an ordinary edit |
| 27 | Reviewers that check only for idiomatic Rust read every design and every change | owner | The first one built a small core without `unsafe` code, which also runs in the browser |
| 28 | What is addressed to a node that is not there is dropped and reported | design | Playback goes on, and the application can find its mistake |
| 29 | Withdrawing takes back an edit and all those after it, and waits for the answer of the audio side | owner, design | Each edit is prepared for the graph that the one before it leaves. Only the audio side knows what has already applied |
