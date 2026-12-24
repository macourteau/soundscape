import { SAMPLE_RATE } from '../session/sound';
import type { Heartbeat } from '../state/heartbeat';
import type { Keeping, Part } from '../state/keeping';
import { levelCurve } from '../state/levels';
import { lastAt, scoreOf } from '../state/score';
import type { Seeking } from '../state/seeking';
import type { SoundModel } from '../state/sound-model';
import { describeMark, duration, ELEMENT_NAMES, listed } from '../words';
import { fillShapes } from './fill';
import { guessMusic } from './guess';
import { clamp, type Layout } from './layout';
import {
  type Frame,
  paintChords,
  paintMarks,
  paintPost,
  paintRecorded,
  paintSelection,
  paintSounds,
  paintTimes,
} from './paint';
import type { Palette } from './palette';
import { TimeScale } from './scale';
import { lerp, shapesOf } from './shapes';
import { Spring } from './spring';

/** The elements that the view draws on or moves. */
export interface Parts {
  stage: HTMLElement;
  sounds: HTMLCanvasElement;
  guess: HTMLCanvasElement;
  /** The ground of the part that was heard. */
  field: HTMLElement;
  invitation: HTMLElement;
  /** Takes the pointer and the keyboard. */
  surface: HTMLElement;
  tip: HTMLElement;
}

/** What the view shows. */
export interface Sources {
  model: SoundModel;
  seeking: Seeking;
  keeping: Keeping;
  heartbeat: Heartbeat;
}

/** Seconds that the guess before the first play covers. */
const GUESS = 1200;

/** Milliseconds for the timeline to fade out, and back in, where motion is unwanted. */
const SWAP = 130;

/** A mark is described when the cursor is this close, in pixels. */
const NEAR = 7;

/**
 * Draws the timeline and moves what belongs to it, outside React.
 *
 * It draws on every beat of the page, and on every frame only while something moves. The style
 * sheet follows it through custom properties on the stage.
 */
export class TimelineView {
  readonly #parts: Parts;
  readonly #sources: Sources;
  readonly #context: CanvasRenderingContext2D;
  readonly #calm = matchMedia('(prefers-reduced-motion: reduce)');
  readonly #stops: (() => void)[];

  /** From 0, controls closed, to 1. */
  readonly #opening = new Spring(12);
  /** Seconds between where playback is drawn and where it is, while a seek travels. */
  readonly #travel = new Spring(11, 0, 0.2);
  readonly #returning = new Spring(20);
  readonly #targeting = new Spring(20);
  readonly #selecting = new Spring(20);

  #layout: Layout;
  #palette: Palette;
  #cursor: number | undefined;
  /** What was marked last stays on the page while its mark fades out. */
  #lastOrigin = 0;
  #lastTarget = 0;
  #lastStretch: Part = { from: 0, to: 0 };
  #lastPosition: number | undefined;
  #guessed: unknown[] = [];
  #request = 0;
  #lastFrame = 0;
  #swap: Animation | undefined;

  constructor(parts: Parts, sources: Sources, layout: Layout, palette: Palette) {
    const context = parts.sounds.getContext('2d');
    if (!context) throw new Error('the browser cannot draw the timeline');
    this.#parts = parts;
    this.#sources = sources;
    this.#context = context;
    this.#layout = layout;
    this.#palette = palette;
    this.setLayout(layout);

    const { model, keeping, heartbeat } = sources;
    const redraw = () => {
      this.#wake();
    };
    let { seek, offer } = model.session.value;
    this.#stops = [
      heartbeat.onBeat(() => {
        if (!this.#request) this.draw();
      }),
      model.session.subscribe(() => {
        const next = model.session.value;
        const isAsked = next.seek !== seek || next.offer !== offer;
        ({ seek, offer } = next);
        // During playback the next beat comes soon enough for everything else.
        if (isAsked || !model.playing.value) redraw();
      }),
      model.hasBegun.subscribe(redraw),
      keeping.stretch.subscribe(redraw),
      keeping.recording.subscribe(redraw),
      model.onHeard((news) => {
        if (news !== 'seekFailed' && 'moved' in news) this.#depart();
      }),
      this.#followDensity(),
    ];
  }

  destroy(): void {
    cancelAnimationFrame(this.#request);
    for (const stop of this.#stops) stop();
  }

  setLayout(layout: Layout): void {
    this.#layout = layout;
    this.#place();
    this.draw();
  }

  setPalette(palette: Palette): void {
    this.#palette = palette;
    this.draw();
  }

  /** Makes room for the controls of each sound, or takes it back. */
  setOpen(isOpen: boolean): void {
    const target = isOpen ? 1 : 0;
    if (this.#opening.target === target) return;
    if (!this.#calm.matches) {
      this.#opening.aim(target);
      this.#wake();
      return;
    }
    // Without motion the stage fades out, changes, and fades in.
    this.#opening.aim(target);
    this.#swap?.cancel();
    const { stage } = this.#parts;
    const swap = stage.animate({ opacity: [1, 0] }, { duration: SWAP, fill: 'forwards' });
    this.#swap = swap;
    swap.onfinish = () => {
      this.#opening.jump(target);
      this.#place();
      this.draw();
      swap.cancel();
      stage.animate({ opacity: [0, 1] }, { duration: SWAP });
    };
  }

  /** The moment at a place on the page that a seek can go to. */
  timeAt(clientX: number): number {
    const { left } = this.#parts.surface.getBoundingClientRect();
    const x = clamp(clientX - left, 0, this.#present);
    return this.#sources.seeking.reachable(this.#scale().time(x));
  }

  /** The place of a moment, as a part of the width of the timeline. */
  placeOf(seconds: number): number {
    return clamp(this.#scale().x(seconds) / this.#present, 0, 1);
  }

  /** The reverse of `placeOf`. */
  timeOf(place: number): number {
    return this.#sources.seeking.reachable(this.#scale().time(place * this.#present));
  }

  get cursor(): number | undefined {
    return this.#cursor;
  }

  /** Points at a moment, or at nothing. */
  setCursor(seconds: number | undefined): void {
    if (seconds === this.#cursor) return;
    this.#cursor = seconds;
    this.announce(seconds ?? this.#sources.model.position);
    this.draw();
  }

  /** What was heard at a moment, in words. */
  describe(seconds: number): string {
    const { model } = this.#sources;
    const { score, levels, marks } = model.drawn;
    const age = model.position - seconds;
    const when =
      Math.abs(age) < 2 ? 'Now' : age > 0 ? `${duration(age)} ago` : `In ${duration(age)}`;
    const chord = lastAt(score.chords, seconds)?.name;
    const playing = (['leads', 'bells'] as const)
      .filter((element) => {
        const notes = score.notes[element];
        const sounds = notes.some(({ start, end = start }) => start <= seconds && end > seconds);
        return sounds && levels(element, seconds) > 0;
      })
      .map((element) => ELEMENT_NAMES[element]);
    const scale = this.#scale();
    const place = scale.x(seconds);
    const mark = marks.findLast(({ start }) => Math.abs(scale.x(start) - place) < NEAR);
    const sound = [chord, playing.length > 0 && `with ${listed(playing)}`].filter(Boolean);
    return [[when, sound.join(' ')].filter(Boolean).join(', '), mark && describeMark(mark)]
      .filter(Boolean)
      .join('. ');
  }

  /** Width of the past, in pixels. */
  get #present(): number {
    const { closed, open } = this.#layout;
    return lerp(closed.present, open.present, this.#opening.value);
  }

  /** Where the names of the elements begin. */
  get #names(): number {
    const { closed, open } = this.#layout;
    return lerp(closed.names, open.names, this.#opening.value);
  }

  /** Width of the part that shows the next seconds. */
  get #ahead(): number {
    return this.#names - this.#present - 8;
  }

  #scale(): TimeScale {
    const { model } = this.#sources;
    const origin = model.session.value.offer?.origin ?? 0;
    const latest = Math.max(model.position, origin / SAMPLE_RATE);
    return new TimeScale(model.drawn.start, latest, this.#present, this.#ahead);
  }

  /** Playback has moved. What is drawn follows it over a moment. */
  #depart(): void {
    if (this.#lastPosition === undefined) return;
    const distance = this.#lastPosition - this.#sources.model.position;
    this.#travel.jump(0);
    if (this.#calm.matches || document.hidden) return;
    this.#travel.value = distance;
    this.#wake();
  }

  #wake(): void {
    if (this.#request || document.hidden) return;
    this.#lastFrame = performance.now();
    this.#request = requestAnimationFrame((now) => {
      this.#animate(now);
    });
  }

  #animate(now: number): void {
    this.#request = 0;
    const seconds = clamp((now - this.#lastFrame) / 1000, 0.001, 0.04);
    this.#lastFrame = now;
    const { offer, seek } = this.#sources.model.session.value;
    this.#returning.aim(offer ? 1 : 0);
    this.#targeting.aim(seek ? 1 : 0);
    this.#selecting.aim(this.#sources.keeping.stretch.value ? 1 : 0);

    const springs = [this.#travel, this.#returning, this.#targeting, this.#selecting];
    if (!this.#calm.matches && !this.#opening.isResting) {
      this.#opening.step(seconds);
      this.#place();
    }
    for (const spring of springs) if (!spring.isResting) spring.step(seconds);
    this.draw();
    const isOpening = !this.#calm.matches && !this.#opening.isResting;
    if (isOpening || springs.some((spring) => !spring.isResting)) {
      this.#request = requestAnimationFrame((now) => {
        this.#animate(now);
      });
    }
  }

  /** Moves everything that slides sideways. Nothing here has an influence on heights. */
  #place(): void {
    const opening = this.#opening.value;
    const names = this.#names;
    const set = (name: string, value: string) => {
      this.#parts.stage.style.setProperty(name, value);
    };
    set('--present', `${this.#present.toFixed(2)}px`);
    set('--names', `${names.toFixed(2)}px`);
    set('--slide', `${(names - this.#layout.open.names).toFixed(2)}px`);
    set('--opened', clamp(opening * 2.5, 0, 1).toFixed(3));
    set('--invited', clamp(1 - opening * 2.5, 0, 1).toFixed(3));
  }

  draw(): void {
    if (document.hidden) return;
    const { model, keeping } = this.#sources;
    const { session, hasBegun, position, drawn } = model;
    if (!session.value.controls) return;
    const context = this.#context;
    const layout = this.#layout;
    const palette = this.#palette;
    const scale = this.#scale();
    this.#fit();
    context.clearRect(0, 0, layout.width, layout.height);

    const { offer, seek } = session.value;
    if (offer) this.#lastOrigin = offer.origin / SAMPLE_RATE;
    if (seek) this.#lastTarget = seek.target / SAMPLE_RATE;
    this.#lastStretch = keeping.stretch.value ?? this.#lastStretch;
    this.#lastPosition = position + this.#travel.value;

    const ahead = this.#ahead;
    const start = Math.max(0, scale.x(drawn.start));
    const now = hasBegun.value ? clamp(scale.x(this.#lastPosition), 0, scale.width) : scale.width;
    const origin = offer && this.#lastOrigin;
    const frame: Frame = { context, layout, scale, palette, ahead, start, now, origin };
    this.#parts.field.style.transform = `translateX(${start}px) scaleX(${
      hasBegun.value ? Math.max(0, now - start) : 0
    })`;

    const { score, levels, marks } = drawn;
    const picture = {
      ...{ score, levels, rows: layout.rows, scale, palette },
      width: scale.width + ahead,
      start: drawn.start,
    };
    paintSounds(frame, shapesOf(picture, context));
    if (hasBegun.value) paintChords(frame, score.chords);
    else this.#drawGuess();

    const selecting = clamp(this.#selecting.value, 0, 1);
    const returning = clamp(this.#returning.value, 0, 1);
    paintTimes(frame, { hasBegun: hasBegun.value, selecting, returning });
    paintMarks(frame, marks);
    paintRecorded(frame, keeping.parts);
    if (selecting > 0) paintSelection(frame, this.#lastStretch, selecting);
    const age = duration(position - this.#lastTarget);
    const isAhead = position < this.#lastTarget;
    paintPost(frame, this.#lastTarget, this.#targeting.value, isAhead ? `in ${age}` : `${age} ago`);
    paintPost(frame, this.#lastOrigin, returning);
    if (this.#cursor !== undefined) paintPost(frame, this.#cursor, 1);
    this.#moveTip(scale);
  }

  /**
   * Gives the canvases the pixels that the layout and the display ask for. The display can change
   * while the size of the page stays the same.
   */
  #fit(): void {
    const density = Math.min(devicePixelRatio, 2);
    const width = Math.round(this.#layout.width * density);
    const height = Math.round(this.#layout.height * density);
    const { sounds, guess } = this.#parts;
    if (sounds.width !== width || sounds.height !== height) {
      for (const canvas of [sounds, guess]) {
        canvas.width = width;
        canvas.height = height;
      }
      this.#guessed = [];
    }
    this.#context.setTransform(density, 0, 0, density, 0, 0);
    guess.getContext('2d')?.setTransform(density, 0, 0, density, 0, 0);
  }

  /** Draws again whenever the display has another density, also while playback is paused. */
  #followDensity(): () => void {
    let query: MediaQueryList;
    const follow = () => {
      query = matchMedia(`(resolution: ${devicePixelRatio}dppx)`);
      query.addEventListener('change', onChange, { once: true });
    };
    const onChange = () => {
      follow();
      this.draw();
    };
    follow();
    return () => {
      query.removeEventListener('change', onChange);
    };
  }

  /** Tells a screen reader which moment is chosen, and what was heard then. */
  announce(seconds: number): void {
    const { model, seeking } = this.#sources;
    if (!model.hasBegun.value) return;
    const { surface } = this.#parts;
    surface.setAttribute('aria-valuemax', String(Math.round(seeking.reachable(Infinity))));
    surface.setAttribute('aria-valuenow', String(Math.round(seconds)));
    surface.setAttribute('aria-valuetext', this.describe(seconds));
  }

  #moveTip(scale: TimeScale): void {
    const { tip } = this.#parts;
    const cursor = this.#cursor;
    tip.classList.toggle('away', cursor === undefined);
    if (cursor === undefined) return;
    const text = this.describe(cursor);
    if (tip.textContent !== text) tip.textContent = text;
    const farthest = this.#layout.width - tip.offsetWidth - 4;
    const left = clamp(scale.x(cursor) - tip.offsetWidth / 2, 4, Math.max(4, farthest));
    tip.style.transform = `translateX(${left}px)`;
  }

  /** Before the first play, a pale guess at the first minutes follows every setting. */
  #drawGuess(): void {
    const { controls } = this.#sources.model.session.value;
    const { guess, invitation } = this.#parts;
    const layout = this.#layout;
    const inputs = [controls, layout, this.#palette, this.#present];
    if (!controls || inputs.every((input, index) => input === this.#guessed[index])) return;
    this.#guessed = inputs;
    const context = guess.getContext('2d');
    if (!context) return;
    context.clearRect(0, 0, layout.width, layout.height);

    const { events, levels } = guessMusic(controls, 0, GUESS);
    const picture = {
      score: scoreOf(events),
      levels: levelCurve(levels, () => 0),
      rows: layout.rows,
      scale: new TimeScale(0, GUESS, this.#present, this.#ahead),
      width: this.#present,
      start: 0,
      palette: this.#palette,
    };
    const size = { width: this.#present, height: layout.height };
    fillShapes(context, shapesOf(picture, context), size, this.#palette, this.#palette.pale);

    // A clearing in the picture for the invitation.
    const [text, canvas] = [invitation.getBoundingClientRect(), guess.getBoundingClientRect()];
    context.save();
    context.globalCompositeOperation = 'destination-out';
    context.translate(
      text.x - canvas.x + text.width * 0.46,
      text.y - canvas.y + text.height / 2,
    );
    context.scale(text.width * 0.78, text.height * 1.05);
    const clearing = context.createRadialGradient(0, 0, 0, 0, 0, 1);
    clearing.addColorStop(0.55, '#000');
    clearing.addColorStop(1, '#0000');
    context.fillStyle = clearing;
    context.fillRect(-1, -1, 2, 2);
    context.restore();
  }
}
