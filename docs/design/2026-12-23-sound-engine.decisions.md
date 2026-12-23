# Sound engine: decisions taken without discussion

| # | Decision | By | Why |
|---|----------|----|-----|
| 1 | Libraries: `libm`, `hound` (WAV), `midly` (MIDI), `wasm-bindgen` | design | Established, and each covers one narrow job |
| 2 | One Worker runs live playback and background work in short slices, instead of two Workers | design | No snapshots to pass between threads; live audio always goes first |
| 3 | A single WASM build with SIMD, no scalar variant | design | Two builds could add numbers in a different order and break exact replay |
| 4 | Relaxed SIMD is not used | design | Its results differ between processors |
| 5 | A tiny offset or flush keeps fading tails from reaching denormal numbers | design | WASM cannot flush them in hardware, and they slow the processor sharply |
| 6 | Control changes are smoothed inside the engine; the smoothing is part of the snapshot | design | No clicks, and replay stays exact |
| 7 | Notes start on their exact sample, not at the next block | design | Block size then has no effect on rhythm |
| 8 | Recordings are streamed to the browser's private file storage from the Worker | design | Hours of audio do not fit in memory |
| 9 | Background exports share the same time slices as seeks; a seek goes first | design | The listener is waiting for the seek |
| 10 | Own synthesis code instead of a Rust synthesis framework | design | All state must be copyable and reproducible |
| 11 | The echo's delay memory runs at 24 kHz | review | The echo is dark, so nothing audible is lost, and 2 s of stereo takes 384 KB instead of 768 KB |
| 12 | A small FFT of our own for wavetables, instead of `realfft` | design review | The library picks its method by processor, which would make browser and command line differ |
| 13 | Fused multiply-add is not used in the engine | design review | WASM has no exact equivalent |
| 14 | Audio blocks go straight from Worker to player over a message channel, driven by consumption | design review | No timers or page code involved, so tab throttling matters less |
| 15 | Saving and recording stay in the one Worker | a review suggested a second | Browser storage works in the background and recordings are never force-flushed mid-play; the combined-load test decides whether this holds |
