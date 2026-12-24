# Sound engine: decisions taken without discussion

| # | Decision | By | Why |
|---|----------|----|-----|
| 1 | Libraries: `hound` (WAV), `midly` (MIDI), `wasm-bindgen` | design | Established, and each covers one narrow job |
| 2 | One Worker runs live playback and background work in short slices, instead of two Workers | design | No snapshots to pass between threads; live audio always goes first |
| 3 | A single WASM build with SIMD, no scalar variant | design | Current browsers all support it, and one build is simpler to test |
| 4 | Relaxed SIMD is not used | design | Its results differ between processors, for a small gain |
| 5 | A tiny offset or flush keeps fading tails from reaching denormal numbers | design | WASM cannot flush them in hardware, and they slow the processor sharply |
| 6 | Control changes are smoothed inside the engine; the smoothing is part of the snapshot | design | No clicks, and replay stays exact |
| 7 | Notes start on their exact sample, not at the next block | design | Block size then has no effect on rhythm |
| 8 | Recordings are streamed to the browser's private file storage from the Worker | design | Hours of audio do not fit in memory |
| 9 | Background exports share the same time slices as seeks; a seek goes first | design | The listener is waiting for the seek |
| 10 | Own synthesis code instead of a Rust synthesis framework | design | All state must be copyable and reproducible |
| 11 | The echo's delay memory runs at 24 kHz | review | The echo is dark, so nothing audible is lost, and 2 s of stereo takes 384 KB instead of 768 KB |
| 12 | Browser and command line need not match bit for bit | owner | Allows standard maths and FFT libraries; notes still match exactly |
| 13 | Audio blocks go straight from Worker to player over a message channel, driven by consumption. Background work drives itself with messages, so it continues while paused | design review | No timers or page code involved, so tab throttling matters less |
| 14 | Saving and recording stay in the one Worker | a review suggested a second | Browser storage works in the background and recordings are never force-flushed mid-play; the combined-load test decides whether this holds |
| 15 | Media keys: a nearly silent audio element plays alongside | design reviews, owner's test | In Chrome on a Mac, play/pause does not reach the page without it; next and previous do |
| 16 | An echo longer than 2 seconds uses the next shorter note value | design review | Keeps the echo on the beat within its memory |
| 17 | The page uses React and Vite; the timeline is drawn on a canvas outside React's rendering | owner, design | Playback updates must not re-render the page |
| 18 | More libraries: `serde` and `postcard` (snapshots), `tsify` and `serde-wasm-bindgen` (typed page messages), `thiserror`, `anyhow`, `js-sys` | implement, step 1 | Standard choices for these jobs; the page's types are generated from the Rust ones |
| 19 | TypeScript 6.0, not 7 | implement, step 1 | The lint tools do not support 7 yet |
| 20 | The seed is 32-bit | implement, step 1 | JavaScript numbers hold it exactly |
| 21 | Levels wander as a function of seed and time | implement, step 1 | Needs no stored state, so it replays exactly |
| 22 | Continuous elements, noise included, play long held notes | implement, step 1 | One kind of event for every element |
| 23 | When the tempo changes, the echo fades between the two delay times over one second | implement, step 1 | Moving a delay bends its pitch |
| 24 | Instruments and effects receive the transport: tempo, bar and beat position, computed in one place | owner's suggestion | Movement can follow the beat, and the composer and MIDI export stop doing the same sum separately |
| 25 | Shared building blocks live in `engine/dsp` and know nothing about music or controls | owner's suggestion | Synthesis and effects are composed from the same parts, with several filters where their character differs |
| 26 | The command line uses `clap`; MIDI files are written with `midly` without its threads | implement, step 3 | Standard argument parser; exports are small enough for one thread |
| 27 | A finished piece ends after 3 seconds below -80 dBFS, or fades out after 180 seconds | implement, step 3 | Longer than the short echoes take. A repeat of the long echo, up to 32 seconds later, would come too late to belong to the piece, and never endless |
| 28 | In a finished piece, held noise, tuned noise, drone, pads and bass start again; bells, leads and percussion do not | implement, step 3 | As the feature set describes |
| 29 | Noise and tuned noise have no MIDI track; instrument changes are markers in the first track | implement, step 3 | They have no notes that would mean anything elsewhere |
| 30 | The reverb runs at half the sample rate | implement, step 3 | Half the work and memory; its sound is dark, so nothing audible is lost |
| 31 | The reverb moves by mixing its delay lines, not by changing their lengths | implement, step 3 | Held notes are not bent |
| 32 | The shared echo repeats every beat | implement, step 3 | A beat is never longer than the echo's memory, so the shorter value of decision 16 serves longer intervals only |
| 33 | The limiter delays the output by 256 samples | implement, step 3 | It has to see a peak before it arrives |
| 34 | Pads, drones and basses are sums of sines, not generated wavetables | implement, step 3 | Upper partials of a detuned table beat 2 to 8 times a second; sines detuned in hertz do not. Nothing has to be prepared, so an instrument can start at once |
| 35 | Darkening an instrument keeps the level of its lowest partial | implement, step 3 | Brightness should not act as a volume control |
| 36 | Each effect declares its delay, a chain adds them up, and exports shift the mix by the master chain's total | owner's suggestion | As in a DAW: the mix lines up with stems and notes, whatever effects the master has |
| 37 | The mixer delays paths that meet to match the latest one, tracks included; a slot that blends an effect with the original delays the original too | owner's suggestion | The largest latency among all chains is known when building, so it never changes while playing |
| 38 | Each bus has a destination, a bus or the master, and sends to other buses; loops are refused when the engine starts | owner's request | One general pass replaces special cases for the echo and the reverb |
| 39 | The level of an element applies after its bus effects | implement, step 4 | As a fader in a DAW: moving a slider does not change how an effect responds |
| 40 | A key or mode the listener picks is reached one note at a time, within about two minutes | implement, step 3 | A sudden change would break the calm; the page has to show that it is on its way |
| 41 | By itself the harmony goes at most two fifths and one mode from home | implement, step 3 | It keeps the character the listener chose |
| 42 | The bass is always exactly on the beat; the pulse control changes how much it plays | implement, step 3 | Loose timing stands out most in the lowest voice |
| 43 | Bells and leads skip a note when none fits every chord it would ring into | implement, step 3 | No clashes, tails included |
| 44 | A struck bell always rings out; eight may ring, and a ninth fades the quietest | implement, step 3 | Stopping a bell sounds unnatural |
| 45 | Equal tuning | owner, first listening | Pure tuning made no difference the owner could hear, and equal tuning is safer when the key moves |
| 46 | In the default scene the noise is about 3 dB quieter, and noise and drone wander over wide ranges | owner, first listening | They were too static. Noise can be turned off or up against a noisy room |
| 47 | Basses have longer releases and slightly longer attacks, and both drift over time | owner, first listening | Notes ended too abruptly |
| 48 | 200 ms ahead is enough in a hidden tab | owner's test in Chrome | One hour, no gaps, and never less than 171 ms in reserve, on a busy computer |
| 49 | The engine keeps the only running beat; the composer, instruments, effects and MIDI files read it. The tempo event only informs the page and MIDI files | implement, step 4 | They agree on every beat to the sample |
| 50 | The drone's filter opens and closes by 0.4 octaves every four bars, closed on the first beat | implement, step 4 | The owner found the drone static. It takes 8 to 16 seconds, too slow for a pulse |
| 51 | Plucked bass patterns use an instrument without sustain, long ones the others; if none suits, any allowed one plays | implement, step 4 | The style stays recognizable |
| 52 | Every track has its place in memory from the first block, about 460 KB per engine; snapshots do not hold it | implement, step 4 | Nothing allocates while playing, instrument changes included |
| 53 | An export names the files that clipped | implement, step 4 | Only the master has a limiter, so a stem could clip unnoticed |
| 54 | "Return to where I was" and the late choices end when playback catches up with where the seek started; the earlier branch is then dropped | implement, step 6 | As in the prototype |
| 55 | A second seek back during an unchanged replay keeps the first starting point | implement, step 6 | The listener came from there |
| 56 | A seek fades for 1 second if no control changed since the target, otherwise 4. The two gains add up to 1 | implement, step 6 | A fade is never louder than the louder side |
| 57 | A seek waits for a running fade | implement, step 6 | At most two engines are heard, and a fade lasts at most 4 seconds |
| 58 | Only one tab saves. Another one plays a timeline of its own and says that it is not saved | implement, step 6 | The simplest rule that cannot damage a saved timeline |
| 59 | A reopened page resumes from the last whole minute, with a fade of 4 seconds | implement, step 6 | Saves are made once a minute |
| 60 | The build identifier is a digest of the engine file | implement, step 6 | It changes exactly when the engine does |
| 61 | The command line takes only the run up to the start of a stretch from the session, and exports with a plain engine | implement, step 6 | A whole session would add snapshots and planned notes that nobody reads |
| 62 | The page draws the timeline outside React, and shows each update when it is heard, not when it arrives | implement, step 7 | Drawing stays cheap over hours, and picture and sound agree |
| 63 | The listener's own scenes, the volume and the day or night page are kept by the page, not by the session | implement, step 7 | They are not part of a timeline |
| 64 | Tempo runs from 30 to 120 on the page | implement, step 7 | The range of the engine; the prototype showed 40 to 90 |
| 65 | The pictures of "Keep current settings" and "Go back to the settings from then" are a pale guess when a musical control changed since the target | implement, step 7 | Exact pictures need the notes of a future that has not been composed; the session could compose it on request later |
| 66 | Picking the key or mode that is already set, or a scene with the same one, does not call back a harmony that has wandered | implement, step 5 | It is never further away than decision 41 allows, and a return nobody asked for would be a surprise |
| 67 | A scene change takes 25 seconds. Levels and amounts glide; key, mode, instruments and bass style start to change at once | implement, step 5 | The slow parts, such as the harmony, have their own pace |
| 68 | "Stay like this" holds for 15 minutes, and the temperature then comes back over 30. A scene change ends it, and cancelling that change resumes it | implement, step 5 | A scene is a wish for something else |
| 69 | "Move on" leaves the harmony within two minutes and replaces up to three instruments, at least four minutes apart | implement, step 5 | Clearly different after a while, without a break |
| 70 | By itself the music changes at most one instrument in four minutes. Changes by the listener do not wait | implement, step 5 | Two changes close together stand out |
| 71 | "Keep current settings" after a seek keeps "Stay like this" but not "Move on" | implement, step 5 | Moving on leaves one particular moment, which the seek has left already |
| 72 | A listener's own scene takes controls that it lacks from Everyday | implement, step 5 | Scenes saved before a control existed still work |
| 73 | The temperature does not change how much bass, bells and leads play | implement, step 5 | Those have their own controls |
| 74 | The noise wanders in level only within the listener's range, without separate swells | implement, step 5 | The range is a promise |
| 75 | Long repeats come from a second echo that the composer opens for single phrases of bells or leads | owner's request for echoes of 1, 2 or 4 bars | Always open, it would repeat notes into chords they clash with, and blur everything |
| 76 | The long echo holds 32 seconds, which is 4 bars at the slowest tempo, and snapshots may take 1.5 MB | owner | Memory and storage have room for it; size and timings are measured |
| 77 | There are two short echoes, one with repeats on the beat and one whose quicker repeats lean slightly to the left and right in turn. The sends of all tracks fade from one to the other every 4 to 8 minutes, and how much an element sends drifts | owner's idea for a ping-pong variant and for sends that vary | The echo control still only sets how much is heard |
| 78 | A replay file starts at the beginning of the timeline, so the control log is kept whole, not for one hour | owner's idea | Everything before a stretch, tails included, is computed again; a log is tiny next to a snapshot |
| 79 | The command line warns when a replay file comes from another version of the engine, and renders it anyway | with the replay file | The music may then differ, which is better than nothing |
| 80 | Exports and recordings are written to the browser's private files and downloaded from there | implement, step 8 | An hour is about 1 GB, which does not fit in memory. Private windows without such files get an explanation |
| 81 | Exports run in slices in the session's Worker, after playback and seeks | implement, step 8 | One hour takes under a minute, and no second engine host is needed |
| 82 | A recording leaves out the fade around a pause and has a 20 ms join where playback jumped while paused | implement, step 8 | It holds the music without gaps or clicks |
| 83 | Record asks "Keep the last one?" until the last recording is discarded, also after a download | implement, step 8 | Hours of sound must not be lost to one press |
| 84 | Whether a scene change is under way comes from the session, not from a clock on the page | with step 8 | A refused or cancelled change is then never shown as going on |
| 85 | A phrase for the long echo plays on a track of its own, whose send is open | implement, step 9b | Older notes that still ring stay out of it, without a gate |
| 86 | One phrase in six asks for the long echo, which gives about 16 an hour in Everyday; it repeats up to three times, without feedback | implement, step 9b | Rare enough to be noticed, and it ends in silence |
| 87 | If the harmony changes so that a coming repeat no longer fits, the long echo fades out within 2 seconds | implement, step 9b | New chords are at least 15 seconds away, so it is silent before it could clash |
| 88 | Echo memories hold 16 bits per sample | implement, step 9b | Half the size, and too quiet a difference to hear |
| 89 | The command line and the page render exports with the same function. This replaces decision 61 | implement, step 8 | One path instead of two |
| 90 | The engine's version in a replay file is a digest of its sources, computed at build time | implement, step 8b | Browser and command line get the same one. A changed comment changes it too, so a warning can be needless, but never missing after a change to the engine |
| 91 | Settings and changes in a replay file that another version of the engine does not know are left out, each with a message | implement, step 8b | The rest still renders |
| 92 | The page asks before it is left only while a recording runs or waits to be downloaded or discarded | implement, step 8b | Nothing else can be lost |
| 93 | Percussion plays 7 to 12 minutes and rests 12 to 15. Switching it on begins a stretch at once | implement, step 9 | The first and last strokes are then still at least 6 minutes apart, and the listener hears what the slider does |
| 94 | Other elements make no change of their own within 4 minutes of a stretch's beginning or end | implement, step 9 | Keeps changes apart without moving the stretches |
| 95 | Percussion stays on the beat at any pulse and shares the bass's two-bar grid. The first beat belonged to the bass alone until decision 99 | implement, step 9 | They move on together |
| 96 | All scenes are within 2 dB of Everyday's loudness, which a test checks | implement, step 9 | Changing scene must not change the volume |
| 97 | Every value of every scene is in `scenes/values.rs` | implement, step 9 | One place to tune |
| 98 | The pads never hold a tritone above the root, and a major seventh above it only together with a third or a fifth | owner's note on Pulse | The bass and the drone hold the root, so it is one more held note. Without the rule one piece had B and F sharp over C for 80 seconds |
| 99 | A low drum opens the bars, and the other low strokes fall on bass notes or halfway through a bar. In bars where the bass plays in threes, the drums play only with it | owner's notes on Pulse | Drums that shared few beats with the bass and left out the first one sounded off the beat |
| 100 | Every stroke is loudest within about 30 ms of its beat. Only the reverse crash swells, and it ends on the first beat of a bar | owner's notes on Pulse | A swell of a quarter of a second was not heard as a hit, and late |
| 101 | Four kits: two tuned to the chord, two with a kick without a clear pitch. All have muted hats and cymbals. A stretch after a rest may bring another kit | owner's notes on the scenes | Variety; the percussion enters anyway, so it is not one more change |
| 102 | Some hats open the send to the short echoes for themselves, in patterns with few strokes | owner's notes on the scenes | The repeats become part of the rhythm and need room |
| 103 | The drones of Still, Pulse and Glass come and go. Most of that is the wide range of their levels in `scenes/values.rs`; their own instruments add up to 2 dB and more change of tone | owner's notes on the scenes | If they still seem static, the ranges are the stronger control. Everyday, Deep and Cover share the steady drones and stay as they are |
| 104 | In MIDI the reverse crash is key 88, which General MIDI leaves unused | tuning | Other programs leave it out instead of playing a crash too early |
| 105 | What was set at exactly the moment that a seek goes to is in force there, for the controls as for the scene | review | Two rules for the same moment gave one scene's sound under another's name |
| 106 | After a failure of the engine the page offers a report and a new piece, next to reloading | owner | Reloading opens the same timeline and could fail at the same moment again |
| 107 | The report is a replay file, still format 1, with an optional moment and reason, and with the changes that were still to come. The page keeps the recipe outside the engine, and the command line plays 20 s past the failure | review, owner's idea | A failed engine cannot be asked for anything, and it plans 15 s ahead |
| 108 | The tests fail below 16 times real time, or when the slowest seek takes over 3.75 s; the fastest of three runs counts | review | Finds a real regression on any runner. To be tightened once the numbers of CI are known |
| 109 | A recording, an export and a seek at once can leave a gap in Firefox when other programs take nearly every core | review | Seen once in two runs beside a render on 18 of 24 cores, never in six runs after it |
| 110 | A bell or a plucked lead counts as heard until it is 20 dB below its strike, the same time for every pitch | review | Counting half a second let 73 notes in 72 hours ring into a chord that they do not belong to. Waiting for silence would make bells rare |
| 111 | A phrase that comes while the long echo still fades is not repeated | review | Simpler than a second memory of 32 seconds, and without a click |
| 112 | The drums change their pattern as soon as the bass changes its style | review | Otherwise they follow the old bass for up to two bars, against decision 99 |
| 113 | WebKit for Linux is left out of the check for gaps. The check holds for it on macOS, and for Chromium and Firefox on both | first run on Linux | The reserve there runs out for 3 to 32 ms under load, but never falls below 149 ms in the others and 176 ms in WebKit for macOS. Safari uses the macOS build |
| 114 | A link to a scene holds every control after its `#`, in 50 characters: a version, bit fields of fixed width and a checksum, written and read by the page in `scene-link.ts`. What a page does not know, or finds out of range, makes it refuse the whole link. Numbers for modes, styles and instruments never change | owner's request for compact links | Links are kept for years, and half a scene is worse than none. Only the page needs it, and a varint format such as protobuf would be longer, because most values exceed 127 |
| 115 | On the way to a key or mode that the listener chose, the harmony thinks four chords through and takes a chord after which as few of them as possible have to stay in the old scale. The rules for chords are the same as always | fix | A chord drawn without looking ahead could hold the note that has to go in two voices, or shut in between its neighbours, for up to 14 minutes. In 28,400 measured choices the slowest took 143 s, and 98 took more than two minutes |
| 117 | A link to a scene has version 2, with 56 characters and room for 64 instruments, only if it allows an instrument with a number of 32 or more. Every other link stays at version 1 with the 50 characters of decision 114. The page reads both, and a number means the same in both | implement, links | Older copies of the page can read every link that they could play. 64 is as many instruments as the engine's set can hold |
| 118 | The functions that write and read links take the table of instrument numbers as an optional argument, which only tests pass | implement, links | High numbers can be tested with the real functions and real instruments before 33 instruments exist, without replacing a module |
| 119 | The limiter raises the mix by 6 dB (boost 2.0) before it measures the peak, after the saturation and after the tap for stems | implement, loudness | The built-in scenes left that room unused: they peak at up to -2.3 dBFS after the boost, and the ceiling is -1. The tone and the stems do not change. The sum of the stems is 6 dB below the mix file, which the README and the feature set say |
| 120 | The volume slider of the page is squared into a gain, and the default is 0.6 | implement, loudness | With a plain gain, the usual loudness would sit at 35 of 100 and quiet listeners would have twice as coarse steps. With the square it sits at 59, and the slider behaves like the level sliders of the engine, where half is 12 dB down. 0.6 is 0.24 dB louder than the earlier default |
| 121 | The place of the slider is stored under a name of its own, `volume-slider`. While that is missing, the plain gain under `volume` is converted when it is read, and is never overwritten | implement, loudness | Reading it again gives the same result, so it cannot be converted twice, and a tab that still runs an older page keeps its own value |
| 122 | OPEN, for the owner: raise the release of the master's limiter from 1 s to 15 s. Not applied | implement, loudness | All element levels, reverb and echo at maximum, 6 scenes, seeds 1 and 2, 5 minutes each. At 1 s: mean reduction 0.39 dB, gain swing within 2 s 1.3 dB (median, averaged over runs), fastest recovery 17 dB/s on average and 25.5 at worst, everything 0.42 dB lower on average in the 0.4 s after a bass note than before it. At 15 s: mean reduction 1.17 dB, swing 0.76 dB, recovery 1.6 and 2.4 dB/s, bass dip 0.24 dB. The largest reduction stays 5.7 dB. Built-in scenes are not affected, because the limiter does not act there. The price is that the level takes over 10 s to come back after a single strong peak. A boost of less than 6 dB is the alternative |
| 123 | One effect, the equalizer, covers bells, shelves, low-passes and high-passes. There is no separate filter effect | implement, equalizer | A filter is an equalizer with one band. Bands in one pass cost little more than one band: four take 1.35 times as long as one, measured in WASM |
| 124 | Equalizer bands use the bilinear transform and 64-bit state, with the curves of the Audio EQ Cookbook | implement, equalizer | It is the state variable filter that the engine already has. The curves get narrower close to half the sample rate, where this music has little but noise |
| 125 | An equalizer has a trim in decibels, although no curve in the wiring uses it | implement, equalizer | A curve on an element would otherwise also change its loudness, and that belongs to the levels in the scenes |
