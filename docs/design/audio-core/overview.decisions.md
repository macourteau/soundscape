# Audio core overview: decisions taken without discussion

| # | Decision | By | Why |
|---|----------|----|-----|
| 1 | Three crates: `sound`, `sound-nodes`, `sound-testing` | design | Built-in nodes in a crate of their own can only use what others can, and the compiler checks it. The names are working titles |
| 2 | A block is a whole number of control steps, and nodes compute step by step | design | The samples are then the same at every block size. A sound card with another buffer size needs a small buffer in between, at most one step long |
| 3 | The control rate is rounded so that a step has a whole number of samples | design | 48 at 48 kHz, 44 at 44.1 kHz |
| 4 | Audio, CV and notes never mix on an edge; conversion takes a node | design | A mistake is refused, not heard |
| 5 | Between layouts, an edge converts by one fixed rule | design | Mono into stereo is needed everywhere, and a node for each would clutter graphs. The rule comes with sub-design 1 |
| 6 | An input without an edge gives no condition | design | It is common while a graph is being edited |
| 7 | A value that is not a number is replaced by silence and reported | design | One faulty node would otherwise silence the whole mix until the next start |
| 8 | A late edit applies at the next block, and the actual time is reported | design | Refusing it would make live edits unreliable |
| 9 | Chance follows from the seed and the id of the node | design | Adding a node changes no other |
| 10 | Notes and chords share an edge | design | Every instrument that follows the harmony also gets notes. An instrument that does not ignores them |
| 11 | The core's time unit is the flick, 1/705,600,000 s. Soundscape keeps its tick of 14,700 flicks | design | Exact at 44.1, 48, 88.2, 96, 176.4 and 192 kHz. A tick is four samples at 192 kHz |
| 12 | Rates from 8 to 192 kHz are tested. The core refuses none above that | design | Lows need `f64` state above 192 kHz |
| 13 | The limits of 10% and of 32 times real time | design | 68 times real time on the development machine leaves room. 32 is the limit of the page's speed test |
| 14 | The design of 2026-12-26 is deleted | design | This one replaces it. Its steps 1 to 3 are built and stay |
