# Audio core: decisions taken without discussion

Numbers of decisions in the sound engine's own file are given as "engine 124".

| # | Decision | By | Why |
|---|----------|----|-----|
| 1 | The crate is `crates/sound`, package `soundscape-sound` | design | It says what is in it. `daw` would promise recording and plugins, `core` says nothing, `mixer` is one of its modules, and `web/audio` is already the player |
| 2 | One crate, and none for `dsp` or for instruments | design | Neither would have a second user |
| 3 | `engine` keeps its name and passes on the types of `sound` | design | `session`, `export`, `cli`, `wasm` and the page keep their imports |
| 4 | `Channel` in `audio.rs`, one side of a block, becomes `Side` | design | The word is needed for the mixer, where the mixer view uses it already |
| 5 | Ids are indices that the project hands out, in the order in which channels are added | design | No look-up while playing. Soundscape adds its channels in today's order, so sums add up in the same order and stay exact |
| 6 | Effects stay with the channel. Layers have none | design | All 59 instruments have `effects: &[]`. The unused chain costs a scan of all instruments for latency, a delay and a peak per layer, and would allocate when a layer starts |
| 7 | A layer is over as soon as its instrument is silent | design | The second condition, a quiet block behind its effects, goes with the effects. At most one block earlier, without sound |
| 8 | A track reserves five layers, and more still play | design | As today. The unused ones take about 16 KB of memory each and no processor time, and are in no snapshot. 100 tracks reserve 8 MB |
| 9 | All sends of a track are taken before its effects and scaled by its fader. Sends of a channel are taken behind both. A channel keeps two inputs, for tracks and for channels | design, review | As today: a dry instrument stays dry, and an echo reaches the reverb as loud as it is heard. The two inputs of the reverb arrive at different times except at 48 kHz. One buffer for both was tried: at 44.1 and 96 kHz the reverb was wrong by more than its own level |
| 10 | A send takes one of two amounts of the profile, `Share::Reverb` or `Share::Echo` | design | Profiles have exactly these two. A third kind is a new field there |
| 11 | How far drums open the echoes moves to the console, as `Send` beside the stroke, for the layer that plays now | design, review | Which stroke echoes is a musical choice. It removes a method from every instrument. For all layers, a new kit would move the share of one that rings out by up to 22 dB |
| 12 | A lane is a straight line from its last value to that for the end of the block | design | Levels, the crossing of the echoes and the gain ahead of the master are such lines today |
| 13 | `Smooth` and `Glide` are helpers in `sound`; their state for the controls is in the console | design | The core then has one kind of automation and no policy of its own |
| 14 | About 15 lanes: 8 levels, reverb, return of the echoes, 2 for their crossing, brightness, bass, room | design | The three echoes share one return today |
| 15 | `beside_bass` of a band becomes `follows`: a lane, and the place at its end | design | The same formula without a bass in it |
| 16 | Movement, yielding, drift and accent stay typed as they are | design | Three kinds of source do not need a matrix |
| 17 | `Chance` takes `impl Into<u64>` and `wander_along` disappears | design | `Element` converts to its number, so calls in the composer and all hashes stay the same |
| 18 | The mixer puts the `stream` of the track into each `Note`; commands do not carry it | design | One source for it. Drift, phases and variation use the same number |
| 19 | The flag "gives way to the chord" in the profile replaces the test for the drone | design | It is a property of the sound |
| 20 | `resembles` is divided: the same method and a shared partial in `sound`, the same element in `engine`. `BRIDGES`, `leads_to` and `InstrumentSet` go to `engine` | design | Who may replace whom is a musical choice. Whether a morph is possible is not |
| 21 | The composer still asks an instrument when a note has faded, and for its attack and sustain | design | These are facts about an instrument and not about levels. `lib.rs` has to stop saying that composer and mixer share nothing but events |
| 22 | The length of a morph is in the command | design | Three minutes is a choice of Soundscape |
| 23 | `Repeats` is in `sound`, without `every`, which counts bars | design | The effect needs distance and number, the composer the bars |
| 24 | `Phrase` is a command for one effect, and there is no general command for effects | design | It is the only one. The place for "set a parameter" is beside it |
| 25 | A command for a channel without an instrument does nothing, and stops debug builds | design | It can only be a mistake in the application. Projects are checked when they are built |
| 26 | The gain that makes room is the `trim` of the master | design | It is one lane ahead of the effects of the master, behind the point where stems are taken |
| 27 | One glue for each project | design | One use. Its members are a list, so a second one is a small change |
| 28 | Without a sidechain an effect gets `None` and hears its own input | design | Saves the copy in every slot. Compressor and equalizer must be tested for it at other rates: a first attempt passed silence, and a yielding band takes the length of the block from its sidechain |
| 29 | `StereoBlock` keeps its fixed size and gets a flag for silence. No pool of buffers | design | In WASM the length is a constant that the optimizer relies on. The storage is hidden, so it can change later |
| 30 | A block stays 128 ticks | research | 64 costs 14% more. 256 does not fit the shortest line of the reverb |
| 31 | Blocks are still split at commands for all tracks at once | design | There are 1.006 stretches per block at most. Splitting only the track concerned can come when a project needs it |
| 32 | No shared converters for all effects at the clock's rate | design | Each return has a stem and a fader at the session's rate, so four ways back are needed. Sleep saves those of silent ones |
| 33 | The equalizer computes two samples per step, in 64 bits. Moving bands go along a straight line that starts a little early | research | It waited for its own last result. Without the early start, a test for clicks fails by 0.2 dB. 32 bits gain nothing (engine 124) |
| 34 | No bank of equalizers across tracks | research | Two tracks in one vector were slower than two samples per step |
| 35 | Vectors in WASM through `core::arch::wasm32`, plain arrays natively. No new crate | design | The arithmetic there needs no `unsafe`, which the workspace forbids. Natively, arrays take 15 to 65% longer in this filter alone, which only the command line notices |
| 36 | Rest means exactly silent, not only quiet | design | Skipping a quiet tail would be a change of sound. Small values are flushed to 0 already |
| 37 | `is_resting` and `skip` have no default | design | An author who forgets them would get an effect that never sleeps, or an echo that jumps |
| 38 | A beat of the tempo is a quarter note in every meter | design | Two meanings of "beat" would appear wherever something is sequenced, as they do in Tracktion |
| 39 | Meters only up to 32 beats, with units up to 1/32 | design | Bars are then whole numbers of units of position |
| 40 | The transport holds only the present section. Bars before it are not known | review | A list of what comes would need a limit, and only the harmonic plan knows it. MIDI files take meters from the events |
| 41 | A change of meter in Soundscape waits for the first chord that is not fixed yet, and for a bar whose number is a multiple of 4. The chord before it lasts 10 to 20 seconds, as on the way to another key | design, review | The next 15 seconds of harmony are fixed. Turns of bells and leads and the tide are groups of 4 bars, patterns of 2, and the numbers of groups go into the hashes. So it takes up to 35 seconds and 4 bars |
| 42 | The core accepts 15 to 300 beats a minute. An interval that does not fit an echo becomes the next shorter value, and below an eighth it is halved | design, review | Nothing asks for more. At 15, an eighth just fits the 2 seconds of the steady echo, but not the 1.5 of the other one |
| 43 | The glide of the tempo keeps its fixed pace in the transport | design | `time_of` and `position_at` have to know it. A second pace has no use yet |
| 44 | Positions are a type of their own, not plain numbers | design | They can no longer be mistaken for ticks |
| 45 | `Scale` has a line and a ratio. Partials, evenness, offset, kit and case stay special cases of `blend` | design | Evenness and offset depend on another setting, and the others are no single numbers |
| 46 | The settings of the reverb are stored with it | design | A restored one has to describe itself. 12 bytes |
| 47 | The mixer view computes past and future with the console and with the settings of effects, which need no sound | design, review | Its copy of the rules for levels, bass and echoes goes away. Its copy of the rules for layers stays |
| 48 | Test tools are a feature of `sound`, not a crate | design | They use `StereoBlock` and effect chains. A crate that depends on `sound` would see other copies of these types than the unit tests of `sound` do |
| 49 | Release builds only are compared for speed, each step with the one before | design, review | They use one codegen unit and full link-time optimization. A call that was not inlined once cost 7% (engine 169). Compared with 5a7c91e only, the gain of steps 2 and 3 would hide what the split costs |
| 50 | Steps are reviewed one by one. They are merged in four groups, each within a short time | review | Every version of the engine starts returning listeners on a new timeline |
| 51 | The same-sound tool goes to `tools/same-sound`, without renders | design | Every step needs it, and so does whoever changes the sound later |
| 52 | A converter goes around a whole chain, as today, and not around the effects that need it | review | Soundscape has no chain in which that is heard. The other way changes today's sound at other rates, for a second use that nobody has |
| 53 | That note ids are unique is a contract, without a check while playing | review | The composer counts them over the whole timeline. They do not arrive in rising order, so a check would need a list of all that sound |
| 54 | A section starts at or after the one before it, also when the tempo changes in between | review | The time of a fixed chord and the bar line it was meant for can then lie apart |
| 55 | In 3/4, four bars just hold the longest figure of bells and leads. Shorter bars get figures of their own | review | A figure is up to 12 quarters long and has to end within its turn |
| 56 | With the control for the meter, links get version 3. Older links, and saved scenes and replay files without a meter, mean 4/4. The mixer view stops counting four beats | review | A link lists every control. A saved scene without a meter would otherwise keep the present one |
| 57 | Track, channel and layer get the meanings in the design, and "track" changes its own | design | These are the words of every workstation, and the mixer view already says channel |
| 58 | `faults` builds its mixer without shared effects as another project | review | A hook for tests in `sound` would not be visible to the tests of `engine` |
| 59 | The 59 instruments ship with the core | design | A snapshot finds them again by id, and there is no second bank |
| 60 | Instruments and effects stay closed enums | design | Trait objects would need a registry for snapshots |
