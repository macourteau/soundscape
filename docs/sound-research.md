# What research says about the sound

For mixing engineers and sound designers who want to improve Soundscape, and for the AI assistants they work with. How the engine works is in the [design](design/2026-12-23-sound-engine.md); start there if you do not know the project.

Numbers in parentheses, such as (225), are rows of the [decisions file](design/2026-12-23-sound-engine.decisions.md), which has exact values and reasons. Where this text and that file disagree, that file is right.

## How far to trust this

- Nearly all published tests used pop, rock or classical excerpts and attentive listeners. We found none on hours of quiet background music.
- "Measured here" means computed from renders or simulations, often with one to three seeds. It says what changed, not whether anyone hears it.
- "The owner" is one listener. Many comparisons were blind, but repeats were few and some differences very subtle. Take the results as a direction for this product.
- † marks a page that refused our automated request or asked for a browser. We read those sources as abstracts, except where the text says more.

Two limits shape most choices. Nothing may tremble at 2 to 8 Hz, because fluctuation is most noticeable near 4 Hz ([Fastl, 1982](https://pubmed.ncbi.nlm.nih.gov/7142033/)†). And moving one slider should hardly change the other elements.

## Glue and dynamics

We found no experiment on "glue" itself. The nearest evidence:

- With loudness matched, mild limiting did not change rated quality and heavy limiting was liked less ([Croghan](https://www.colorado.edu/slhs/media/230)).
- Among 130 listeners, compressing single tracks was chosen more often than chance, and compressing the full mix was not ([Campbell and others, 2017](https://repository.uwl.ac.uk/3324/1/Listener%20preferences%20for%20alternative%20dynamic-range-compressed%20audio%20configurations_Unpublished%20version.pdf)). The attack of 0.5 ms and release of 5 ms say little about slow glue.
- Engineers recommend 1.5:1 to 2:1, little reduction and a medium to slow attack ([Sound on Sound](https://www.soundonsound.com/techniques/sos-guide-mix-compression), [a second article there](https://www.soundonsound.com/techniques/how-when-use-mix-compression)). One article on mastering ambient music without drums advises against compression ([iZotope](https://www.izotope.com/en/learn/mastering-ambient-music-without-drums)).
- Level modulation becomes audible at a depth of about 2 to 5% ([McBride](https://arxiv.org/pdf/2510.14159), a preprint). Measured here at 2 to 8 Hz, a 2:1 setting moves the mix by about 3%, 1.5:1 by about 2% and very slow settings by less than 1%. Our guess is that this small shared movement is what people call glue.

**What the project does.** One gain for the whole mix at 1.5:1, with a soft knee, 30 ms attack, a release in two stages (100 ms and 12 s) and a low cut in the detector (225). It averages 2 to 3 dB of reduction in every scene. The owner found 2:1, 1.5:1 and a version on some elements only equally good; 1.5:1 won because it moves the other elements least.

The threshold follows the usual level of the last 20 s and shifts at once with a slider (226). In a simulation with the mix 9 dB louder, a fixed threshold at 2:1 took 7.2 dB instead of 2.5: an automatic volume control.

**Not built.** Compressing the percussion raised its peaks by 0.8 to 1.8 dB, the wrong direction for drums that should not startle. A compressor on the bass evened its notes by only 0.3 to 0.5 dB (both measured here). That effect exists (130, 131), but no bus uses it.

**Open.** Whether the movement is the reason for the preference. A blind, repeated comparison with a slow setting of the same average reduction would tell.

## Equalizers and low cuts

- The [Audio EQ Cookbook](https://www.w3.org/TR/audio-eq-cookbook/) curves get narrower near half the sample rate. For a 3 dB bell at 3 kHz the error is 0.14 dB (measured here), so this dark mix does not need matched designs such as [Vicanek's](https://www.vicanek.de/articles/BiquadFits.pdf).
- Engineers cut the lows of a reverb at 200 Hz ([Sound on Sound](https://www.soundonsound.com/techniques/how-optimise-your-reverb-treatments)) or 600 Hz ([Production Expert](https://www.production-expert.com/production-expert-1/abbey-road-reverb-trick-the-filter-placement-myth)).
- For "cut the mud at 300 Hz" we found no controlled test. A 3 dB dip there on the pads, with loudness made up, left the bells where they were (measured here).

**What the project does.** Every element has a low cut of 12 dB per octave (330). While a bass plays, most of the cuts rise (336):

| Bus                             | Without a bass | With a bass |
| ------------------------------- | -------------: | ----------: |
| Drone                           |          32 Hz |      250 Hz |
| Tuned noise                     |          55 Hz |      300 Hz |
| Pads                            |          70 Hz |      300 Hz |
| Bells                           |          95 Hz |      250 Hz |
| Leads                           |         130 Hz |      200 Hz |
| Reverb input (24 dB per octave) |         120 Hz |      250 Hz |

A gain of 0.2 to 2.6 dB makes up the loudness. The owner said yes to the high cuts both times they were hidden among four versions, and called them cleaner. The choice rests on that alone.

Wide bands on noise, tuned noise, drone and pads wander by up to 3 or 3.5 dB within 18 to 32 s (337). The owner liked this as much as the mix without it, so it is no proven gain.

**Not built.** A master equalizer (no fault is common to all scenes) and matching to a target spectrum (turning one element down would raise others).

## Making room between elements

Within one critical band, noise hides a tone about 4 dB weaker; a tone hides only noise about 24 dB weaker ([Painter and Spanias](https://www.csd.uoc.gr/~hy474/bibliography/PerceptualCodingAudio.pdf)). More noise therefore buries music quickly. Studies of automatic unmasking are weak support: listeners preferred the results of [Ronan and others](https://arxiv.org/abs/1803.09960v1) to plain sums, but the preprint has been withdrawn.

**What the project does.** Noise, tuned noise and pads give way by up to 3 dB around 700 Hz to leads and bells (338). The owner said yes to this and was unsure about the version without it. The dip opens in 0.15 s and closes over 2 s, too slowly to pulse.

In our masking model, unchecked by listening, other sounds covered 98 to 100% of the short echoes. The echo return is therefore steeper, and pads send nothing to it (170, 171). In Pulse, less bass and more percussion brought the covered share of the drums from 28–51% down to 18–31% (172, 173).

**Not built.** Ducking the bass under the low drum: the owner heard no advantage (339).

## Reverb and echo

- In mixes of ten songs, every one with its reverb at -9 LU or more against the mix was judged too reverberant, and -14 LU was about right ([De Man and others, 2017](http://www.brechtdeman.com/publications/pdf/jaes-DREAMS-hires.pdf)).
- Orchestral music needed 4 to 5 dB more reverb than solo music to sound as reverberant ([Griesinger](https://www.akutek.info/Papers/DG_How_Loud.pdf), informal tests). Pads leave no gaps either, so -14 LU may be dry here. That is our inference.

**What the project does.** Decay is 8 s, with 6 s in the lows and 2 s in the highs. The reverb moves by mixing its delay lines and not by changing their lengths, so held notes are not bent (31). Scenes were set between about -10 and -16 LU (172); Deep later went back to less reverb, because the owner preferred its earlier balance (343).

A long bell still rings when its repeat arrives. The two add up to anything from silence to +6 dB, and in 37 of 53 random pieces a tone broke off by more than 3.5 dB (measured here). Bells and leads are therefore tuned by at most half a cycle per echo time (0.5 Hz at 60 BPM), and repeats arrive exactly on time. That leaves 5 of 54 (274, 275). Allpasses, a drifting delay and an echo that ducks did worse.

**Not built.** A pre-delay for bells and plucked leads (it needs a second reverb send) and early reflections (comb filtering in mono).

**Open.** Preferred reverb level differs between headphones and loudspeakers, but the abstract does not say in which direction ([Leonard and others](https://www.aes.org/e-lib/browse.cfm?elib=16787)†). Some bells still lose too much to their echo: 27 dB in one random piece (363).

## Oscillators

By a hearing model, a four-point polyBLEP sawtooth has no audible aliasing up to a fundamental of 7.8 kHz, a two-point one up to 2.1 kHz ([Välimäki and others, 2012](https://mac.kaist.ac.kr/pubs/ValimakiPeknenNam-jasa2012.pdf)).

**What the project does.** Sawtooth, triangle and pulse come from tables with one level per octave, whose strongest unwanted line is 94 dB below the fundamental (126).

Pads, drones and most basses are sums of sines (34). Two waveforms detuned in cents beat faster in every higher harmonic; sines detuned in hertz do not.

In equal temperament, the fifth harmonic of D3 lies 6 Hz from F♯5. A harmonic within 20 cents of a note in the tuning is therefore moved onto it, which cut trills in one pad from 43 to 8 of 300 pieces (288, measured here). Basses keep their fifth harmonic weak, because it is a major third even under a minor chord (254).

## Filters and analog character

- A reviewer reports 0.003% distortion and noise for one summing mixer ([Sound on Sound](https://www.soundonsound.com/reviews/rupert-neve-designs-5057-orbit)). Whether listeners preferred analog or digital summing depended on genre in a test with 21 people ([Tarr and others, 2014](https://www.aes.org/e-lib/browse.cfm?elib=17459)†).
- Total harmonic distortion does not predict audibility; a measure based on the curvature of the transfer function does better ([Lee and Geddes, 2003](https://cdn.shopify.com/s/files/1/0142/2848/8292/files/12465.pdf)). It was fitted to one piece.
- In a blind test of transformers, the bass samples were told apart ([Woods](https://eprints.hud.ac.uk/id/eprint/35000/)). Hysteresis distorts low notes more at low levels, the opposite of a soft curve ([Whitlock](https://artistrelations.com/a/audio_edu/audio_xformers.pdf)).
- The transistor ladder bends the signal at every stage ([Levien](https://levien.com/ladder.pdf), after a paper that we could not read).
- An oscillator chip of the kind used in vintage synthesizers typically drifts by 50 ppm, about 0.1 cent ([V3340 data sheet](https://akizukidenshi.com/goodsaffix/v3340.pdf)). We found no careful measurement of whole instruments.

**What the project does.** Soft curves act on each note alone (158). On a C major chord, a curve makes difference tones at 62.4 and 68.0 Hz, which beat with a bass on C2 about three times a second.

Four instruments go through a ladder with a curve at each stage (310). In a blind test the clean bass was too boomy and both weak and strong drives lacked body, so the chosen drives lie between. More resonance and a longer sweep bring back the second and third harmonics (311).

**Not built.**

| Idea | Reason |
| --- | --- |
| Summing emulation, crosstalk, console noise | Too small to hear, or breaks stems and silence |
| Tape hysteresis | Twice the cost of the whole engine, before the 16-times oversampling of the [published model](http://web.archive.org/web/2020/http://dafx2019.bcu.ac.uk/papers/DAFx2019_paper_3.pdf) |
| Wow and flutter | Bends held notes, or falls into 2 to 8 Hz |
| Voices that differ in pitch and filter and wander | Compared by ear, not chosen by the owner (161) |
| Transformer model, noise that rides on the tones, color that follows the operating level | Only modelled offline; no listening result is recorded |

The last row is the least explored of these.

## Unison and mono

In mixes of eight songs, the side signal had about a tenth of the power of the middle ([De Man and others, 2014](https://archives.ismir.net/ismir2014/paper/000293.pdf)). We found no study of how much unison is pleasant over hours.

**What the project does.** Two equal tones, one per ear and a fraction of a hertz apart, sound steady on headphones and cancel on one speaker: pads swayed there by 4 to 6 dB. Each partial is therefore a middle tone plus a weaker one that is opposite on the two sides, and the sway in mono is about 1 dB (136, 137). The price is less width and more movement in each ear.

Soft strings and Singing bowl play in true unison: a main voice and two weaker companions that come out over 10 and 4.5 s and recede (320). The owner preferred it blind for the bowl and said yes to it for the strings. A partial loses at most 3 dB on one speaker (321). In chords, notes that share a partial can still cancel now and then (322).

**Not built.** Wideners based on delay or phase, which fail in mono, and crossfeed, for which we found only its makers' claims.

## Models of real instruments

**Piano** (280 to 287, 307).

| What | Source | In the model |
| --- | --- | --- |
| Stiff strings make partials sharp | [Fletcher, 1964](https://physics.byu.edu/docs/publication/1501) | Tested against recordings of a [Steinway B](https://theremin.music.uiowa.edu/MISpiano.html) and a [Knight upright](https://github.com/sgossner/VCSL) |
| Strings sharing a bridge decay in two stages | [Weinreich](https://www.speech.kth.se/music/5_lectures/weinreic/weinreic.html) | Two sines per partial. In a recorded C4 the first partial falls 38 dB per second for a second, then 3 to 4 |
| Felt stiffens with force, exponent 2.2 to 3.5 | [Russell](https://www.acs.psu.edu/drussell/piano/nonlinearhammer.html) | Contact computed for each stroke |

Two departures are deliberate. Octaves are stretched less than usual, because wider ones fluttered by up to 4.9% against the pads (281). The dip that a real note has after about a second is left out, because it became a hole on one speaker and with the echo (307). In the mix the grand piano sounded synthetic until its short echo was turned down by 9 dB: from about a second after a stroke, the echo had been as loud as what still rang, or louder (388). For the felt strip of the upright we found no measurement, so its darkness is a choice.

**Tines** (267 to 271). The pickup's uneven field makes most of the harmonics. One curve gives the second and third harmonics of a measured A4 at three strengths within 1.5 dB (268); we read the measurements off a figure by [Falaize and Hélie](https://hal.science/hal-01390534)†. Decay follows [Shear's thesis](https://www.mat.ucsb.edu/Masters/GregShearMasters2011_12_5.pdf). Upper modes at 7.11 and 20.25 times the note are second-hand, through [another thesis](https://projekter.aau.dk/projekter/files/719175589/Master_Thesis_Real_time_physical_model_of_the_Rhodes_Electric_Piano_Tobias_Sonderbo.pdf), and their levels are a guess. By choice the model is warmer than the original.

**Bowls and bells.** A struck bowl beats because each mode splits in two, several hertz apart ([Terwagne and Bush](https://arxiv.org/pdf/1106.6348)). Here companions stay below 1 Hz, and inharmonic partials move to notes of the harmony (140). The starting ratios come from a [list in the Csound manual](https://csound.com/manual/misc/modalfreq/) that itself says "Caveat emptor": a weak source.

**Plucked bass** (300 to 303). In [recordings of a double bass](https://theremin.music.uiowa.edu/MISdoublebass.html), notes reach half height after 8 ms, begin with a burst up to 5 kHz and lose their upper harmonics first. Their pitch does not fall. Upright follows all of this, on the evidence of one set of recordings.

**Repeated bass notes** (400, 401). Long notes at one pitch that follow each other in step sound like a single one. Each note therefore gives way shortly before the next has risen, which leaves a dip of 2 to 4 dB, and begins up to 2 dB louder and a little brighter. In a blind comparison the owner preferred this to half as much of both.

**Beating harmonics** (288, 420 to 422). Two tones up to about a semitone apart tremble when both last. Held sounds made of sines move a harmonic that is less than 20 cents from a note onto it. Where that is not enough, the weaker of the two tones fades while the other sounds. In 300 random pieces this cut the pads that trill from 47 to 4.

**Heard and declined** (430). The third harmonic of a bass can still beat with the pads, and so can the two notes of a major seventh low in the pads. Repairs for both worked by every measurement. In a blind comparison they were not worth it: the bass lost body, and the chords became less alive.

**Not built.** Waveguides (decaying sines do the same here and can be tuned) and vibrations along the piano string (they matter in the low bass, which no lead plays).

## Morphing between instruments

- Partials without a counterpart can fade in at their own frequency without splitting the sound in two ([Kazazis and others, 2016](https://www.mcgill.ca/mpcl/files/mpcl/kazazis_2016_dafx.pdf), the authors' own listening).
- Rough just-noticeable steps are 1 semitone of brightness, 1.5 dB and 0.2 semitones of pitch, from pilot data ([McDermott and others, 2010](https://mcdermottlab.mit.edu/papers/McDermott_etal_2010_intervals.pdf)).

**What the project does.** Partials that differ fade out and in, one place after the other, and no frequency slides (140). Held notes follow the morph; struck ones keep their color (141). Noise bands never pass through widths of 1 to about 50 Hz, where they tremble (142). Distant instruments are reached in up to three steps (151, 192).

**Open.** We found no test of morphs that last minutes or play in the background. The limits for even steps (197) come from a distance measure of our own that no listener has checked.

## Sample rates

The engine generates sound at any whole rate from 8 to 192 kHz; notes and times do not change (362), and no converter such as [rubato](https://github.com/HEnquist/rubato) is needed. Above 24 kHz there is only noise, about 45 dB or more below the mix, so a higher rate only serves a project or a device. The page plays at 48 kHz, and the browser [must convert](https://webaudio.github.io/web-audio-api/#dom-audiocontext-audiocontext) for other devices.

**Open.** Safari has an [open report](https://bugs.webkit.org/show_bug.cgi?id=258864) of distortion after switching to Bluetooth. We have not recorded a test.

## Loudness and tone

- EBU gives -20 to -16 LUFS as an interim range for streaming without metadata ([R 128 s2](https://tech.ebu.ch/docs/r/r128s2.pdf)). A web page has no normalization, so we use it only as orientation.
- A balance made loud gets thin when played softly, because bass fades faster than midrange (ISO 226, for pure tones; [on its 2023 revision](https://www.jstage.jst.go.jp/article/ast/45/1/45_e23.66/_article/-char/en)).
- For steady office noise, 23 people preferred spectra that fall by 7 to 9 dB per octave band, and pink noise was among the worst ([Hongisto and Oliva, 2018](https://www.euronoise2018.eu/docs/papers/317_Euronoise2018.pdf)). Part of that is loudness, because the sounds were matched in dBA. Commercial recordings fall by about 5 dB per octave between 100 Hz and 4 kHz ([Pestana and others, 2013](https://joshreiss.github.io/documents/2013/Pestana%20Ma%20Reiss%20-%20AES135.pdf)).

**What the project does.** Scenes come out near -20 LUFS, within 2 dB of Everyday (96, 119), and within 4 dB of it with A-weighting as a check for quiet listening; Deep may differ by 5 (174, 344). The noise falls by 8.3 dB per octave per hertz, or 5.3 per octave band: darker than pink, at the cost of hiding less of the room above 1 kHz (132). A gain that follows the sliders makes room when many are up, so the limiter hardly acts (277).

**Not built.** Loudness compensation tied to the volume (the page cannot know the level at the ear) and a true-peak limiter (true and sample peaks differed by at most 0.1 dB, measured here).

## Where help would count most

1. Blind comparisons by more ears, matched in loudness, of the glue, the high low cuts, the yielding bands and the unison. Each rests on one listener.
2. The same mix on loudspeakers, small speakers and one earbud. The mono behavior is computed.
3. An hour of work with a change left on. We have only short comparisons.
4. Measurements that we could not find: a piano with a felt strip, the upper modes of tines by strength, and the drift of whole vintage synthesizers.
