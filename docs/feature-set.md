# Soundscape feature set

Status: approved as the basis for the UX design. This document says what the page does. Screen layout and wording belong to the UX design; engine structure belongs to the technical design.

## Purpose

A web page that generates endless, synthesized ambient music for background listening during desk work. It is tuned for headphones and for a browser tab that stays open but hidden for hours.

The default sound is mostly texture, with a loose pulse, a slow steady bass, bells and occasional soft leads. It should be pleasant enough to enjoy and even enough to forget.

## Principles

- **Slow by default.** Sounds overlap and fade. Nothing starts or stops abruptly.
- **Layers fit together.** Every melodic layer reads the same harmonic plan.
- **Predictable rhythm, evolving sound.** A repeating pattern may continue for a long time while its timbre changes slowly.
- **Repeatable.** The same seed and the same logged control changes produce the same sound.
- **Honest.** No claims about brainwaves or productivity. No sound pressure readout, because a page cannot measure the level at the ear.

## Sound elements

| Element | Description | Default scene |
| --- | --- | --- |
| Noise | Dark broadband bed with adjustable tone, from off to strong. Still, or moving slowly like wind far away | On, low |
| Tuned noise | Noise filtered through the current chord, from dark and airy to high and glassy | On, low |
| Drone | Root, fifth and octave, moving very slowly | On |
| Pads | Wide, dark, slow to fade in and out | On |
| Bass | Mono, warm, 3 to 5 notes, mostly root and fifth. Two styles: long smooth notes, and short plucked patterns | On, slow and steady |
| Bells | Soft strikes on glass, metal or wood that ring on, single or in short figures | On |
| Leads | Soft plucks, piano, tines and harp, or tones that glide, in phrases of a few seconds followed by a gap | On, occasional |
| Muted percussion | Low thuds and kicks, some without a clear pitch, taps, brushed strokes and very muted hats, which sometimes feed the echoes. Rarely a crash or a reverse crash at a very low level. No crisp highs | Off |
| Rain, surf, gongs | Textures and rare low strikes | Later version |

Effects: a dark reverb, echoes timed to the beat (one of them leans gently to the left and right in turn, and a long one sometimes repeats a single phrase 1, 2 or 4 bars later), a glue that lowers everything a little while the whole is loud, so that the sounds move together, gentle saturation, and a limiter as a safety net.

## Musical behaviour

- **Shared harmony.** The system plans ahead. Pads change one voice at a time, every 20 to 60 seconds by default and down to about 10 seconds in livelier scenes.
- **Bells and leads** take turns. A bell plays only if it fits both the current and the next chord, or will have faded before the change.
- **Low register.** Either the drone or the bass owns the lowest range, never both.
- **Tempo** is steady and set by the listener, around 60 BPM by default. The system never drifts it. A changed tempo glides to its value. Whole to eighth notes, dotted notes, triplets and rests are all available.
- **Pulse** runs from free-floating to clearly pulsed. The default is loose.
- **Eventfulness** sets how many occasional events (bells, leads, rare strikes) happen. Repeating bass and percussion parts are not counted against it.
- **Percussion** plays in regular stretches of 6 to 12 minutes, then rests for at least as long as one section. It never plays isolated random hits. By itself it changes its kit only while it rests.
- **Mode and key** can each be allowed to change over time, with separate checkboxes. Each move alters at most one note of the scale.

## Evolving instruments

An instrument profile holds the envelope (ADSR), harmonics or waveforms, filtering, detune, breath, motion, width and effect sends of a sound, how hard its notes are driven into a soft curve, how far they differ from each other in pitch and filter, and how a damper stops them.

| Element | Instruments |
| --- | --- |
| Noise | Brown, Far wind |
| Tuned noise | Airy, Night air, Glassy, Aeolian, Frost |
| Drone | Slow organ, Soft reed, Breathing organ, Breathing reed, Hollow pipe, Rubbed bowl, Blown bottle, Humming string |
| Pads | Warm analogue, Bowed metal, Soft strings, Breath flutes, Hollow wood, Drifting pulse, Distant horns |
| Bass, long notes | Round, Sub, Slow analogue, Warm sub, Hollow, Velvet, Reedy |
| Bass, plucked patterns | Rubber, Upright, Soft upright, Palmed, Low tines, Velvet, Reedy |
| Bells | Small glass, Bronze, Soft vibes, Singing bowl, Rubbed glass, Rosewood |
| Leads | Soft pluck, Long pluck, Sine pluck, Felt piano, Felt upright, Grand piano, Electric piano, Soft tines, Thumb piano, Hollow harp, Gliding sine, Gliding string, Hollow glide |
| Muted percussion | Felt drums, Hand drums, Paper drums, Wood drums, Skin drums, Soft machine |

Each scene allows the ones that suit it. The listener can allow others. Singing bowl is chosen about a third as often as the rest.

- Profile settings drift slowly within limits.
- Similar instruments **morph** from one to the other over a few minutes.
- On the way to one that is less similar, an element may pass through up to two others that lie between. It takes one step at each change, and uses only instruments that the listener allows. A step is a morph, or a handover between two instruments that sound nearly the same. "Stay like this" and "Move on" go straight to the instrument they want.
- Different instruments **hand over**: later notes use the incoming profile while earlier notes finish in the outgoing one. Pads hand over one voice at a time.
- A note that is held through a morph goes along with it: its harmonics get stronger or weaker, but never change their pitch. A struck note, or one that finishes in an outgoing instrument, keeps its own envelope and harmonics.
- At most one layer changes instrument, enters or leaves in any 4 minutes. A soft noise swell may cover the change.

## Temperature

Temperature sets how far and how often harmony and instruments change. It does not affect how many notes play, or the tempo. It works like a thermostat, showing both the set value and the current value.

- **Stay like this** remembers the current harmony and instruments, lowers the temperature and pulls the sound back towards that moment. It holds for about 15 minutes, then eases back to the set value over about 30. Pressing it again renews it. Notes keep varying throughout. The kit of the percussion comes back only after a rest, so it can miss the 15 minutes.
- **Move on** goes to a clearly different harmony and set of instruments, with a brief rise in temperature, then settles. The kit changes only after a rest here too, so it may follow later or not at all.
- The mode and key checkboxes still apply: temperature never causes a change they forbid.

## Controls

First view: play/pause, master volume, scenes, brightness, tempo, eventfulness, noise, temperature with its two buttons, "Less of that", seek, record and the timeline.

One step further: a slider per element, pulse, key and mode, instrument choices, reverb and echo.

- Each element slider is a fixed value or a range the system wanders within.
- **Less of that** turns down the most noticeable recent sound, says which one it chose, and offers undo and the next most likely choice.
- Every control responds within about two seconds, by sound where possible and otherwise by a visible acknowledgement.
- Each sound is balanced once, in advance. The page does not level overall loudness automatically, because turning one sound down would raise the others. There are two exceptions. When many sliders are far up, the whole mix gets room below full scale, so that the safety limiter does not have to push it down. That gain follows the sliders and not the music. And the glue takes back 2 to 3 dB while the whole is loud, however loud the listener wants it. One slider changes the other sounds by 1.6 dB at most through both together, and by up to 2.4 dB for a few seconds. Turning any of them up still makes the whole louder.

## Scenes

A scene sets every control and the allowed instruments. Changing scene crossfades slowly. Starting set, with working names:

| Scene    | Character                                          |
| -------- | -------------------------------------------------- |
| Everyday | The default described above                        |
| Still    | Drone, pads and tuned noise; very few events       |
| Pulse    | Clear pulse, plucked bass, percussion in stretches |
| Glass    | Bells and glassy leads, light bass                 |
| Deep     | Dark, low and slow, with long bass notes           |
| Cover    | Stronger noise, few events, no leads               |

Listeners can save their own scenes. They can also copy the current settings as a link to the page, and import such a link from the clipboard. Opening the link goes to the same settings, without starting the sound. It holds the value of every control and the allowed instruments, but no name, seed, volume or timeline.

## Seeking and history

- Buttons for 30 seconds, 1 minute and 5 minutes back, and a 2D timeline that reaches back one hour.
- **No control changes since the target point:** the seek starts at once with a short fade.
- **Control changes since then:** current playback continues while the page asks which to use, then fades gradually to the target point:
  1. Replay my changes
  2. Keep current settings
  3. Go back to the settings from then, and hold them
- Touching a control during replay stops the replay of that control only.
- **Tab hidden (media keys):** the page replays the changes without asking. When the listener returns, it offers the other two choices and "Return to where I was", until playback catches up to the point the seek started from.
- Noise is logged and rewinds like any other control. Master volume does neither.
- After a seek and a change, the earlier timeline is kept so that "Return to where I was" works.

## Recording

- Record, stop, download. The recording contains what was heard, including seeks, but not master volume, with a fade of about 2 seconds at each end.
- **Save something already heard:** select a stretch of the timeline and export it.
- **MIDI:** a stretch can also be exported as a standard MIDI file, with one track per melodic or percussive element, plus tempo and note strength. It carries the notes, not the sound: noise, timbre and effects are not part of it.
- **Two ways to save a stretch,** for audio, separate tracks and MIDI alike:
  - **As heard** (default): exactly what played, including earlier notes and tails, with a fade of about 2 seconds at each end. In MIDI, a note already sounding starts with the file, and one still sounding at the end stops there.
  - **As a finished piece:** starts from silence and builds up. Long notes already sounding start again with their normal attack; earlier bells, leads and percussion are left out. At the end no new notes begin, held notes are released, noise fades, and the effects ring out until nearly silent. Audio files are therefore longer than the selection, while MIDI ends with it.
- **Separate tracks:** the command-line renderer can also write one audio file per sound element, plus one each for the reverb and the three echoes. Together they add up to the mix before the master's effects and limiter, which make it 6 dB louder, or less while many sliders are far up. An element that changes instrument stays in one file. The page may offer this in a later version.
- **Sample rate:** the command-line renderer can generate the sound at any whole rate from 8,000 to 192,000 Hz instead of 48,000, for a project or a device that needs it. The notes are the same at every rate. A rate above 48,000 Hz adds only faint noise above 24 kHz, higher than people can hear. One below 44,100 Hz leaves out the highest sounds.
- **Replay file:** the page can save the recipe of the whole timeline, usually a few kilobytes: its seed, settings and every change the listener made. The command-line renderer turns it into audio, separate tracks or MIDI, in full or for a stretch. The same version of the engine is needed for the same music.
- **If the engine fails,** the page offers to reload, to save a replay file that leads to the fault, and to start a new piece with the listener's settings. The file says nothing about the listener or the browser.
- Long recordings are written to browser storage as they go, not held in memory. One is kept until the listener discards it.

## Running in the background

- Audio does not depend on the tab being visible. Drawing stops when the tab is hidden and slows when nobody interacts.
- Media keys: play/pause; Previous goes back 30 seconds; Next changes to the next scene. Previous during a scene crossfade cancels that scene change.
- Seed, settings, change log and latest state are saved locally about once a minute, so a closed tab or restart can resume.
- Playback starts quietly and fades in.

## Visuals

The timeline is the main visual. It shows levels, events, harmony and control changes over time, and it is also the seek bar. An optional 3D view, and the timeline alone in full screen or in a small floating window, may follow in a later version. Nothing flashes or pulses with the sound, and reduced-motion settings are respected.

## Delivery

- The repository is public. A CI build publishes the page to GitHub Pages as a standalone static site: no server, no external requests, and paths that work under a project subfolder. The licenses of the libraries it uses are published with it, in `licenses.txt`.
- GitHub Pages cannot send custom response headers, so the page must not need shared memory between threads (cross-origin isolation).
- A command-line renderer writes audio, separate tracks and MIDI files. Once a day, if it has changed, it is released on GitHub for macOS, Windows and Linux, on ARM and x86-64 processors. The programs for macOS and Windows are signed. The licenses of the libraries in it are in each archive.

## Left out

- Pausing when headphones disconnect: Chrome does not report it without microphone permission.
- Voices, choir sounds and vowel-like filtering, which attract attention the way speech does. For the same reason, the noise and pads do not pulse at 2 to 8 times per second.
- Binaural beats: the evidence is contradictory.
- Microphone use, accounts, statistics, streaks and social features.

## First version and later

The first version contains everything above except the elements and views marked as later.

Build order:

1. Rust engine with an offline renderer that writes audio files, so sound and exact replay can be judged and tested without a page.
2. Noise, drone, pads and bass on the shared harmonic plan.
3. Bells, leads, drifting and changing instruments, temperature.
4. The page: playback, controls, scenes, background behaviour.
5. Timeline, seeking, recording and export.
6. Muted percussion and the remaining scenes.

## To prove early

| Question | Why it matters |
| --- | --- |
| Is the sound pleasant for a full work session? | No other feature makes up for it, and no study found covers hours of listening |
| Is replay exact, including reverb tails, instrument changes and a second seek? | Seeking and export depend on it |
| How long does a seek take, and how much memory does an hour need? | Desk estimates: up to 9 seconds for the oldest points on a slow machine, 60 MB of memory and 120 MB of browser storage |
