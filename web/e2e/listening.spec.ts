import { LISTENING_PAGE } from '../playwright.config';
import { download } from './downloads';
import { expect, ONE_BROWSER, test, type Page } from './test';

/** What the page offers for measuring, as far as the tests need it. */
interface Listening {
  output: AudioNode;
  state: { position: number; gaps: number; block: number };
  open: {
    clock: { position: number };
    ready: Promise<number[]>;
    tapes: { read: (quantum: number, left: Float32Array, right: Float32Array) => void }[];
  };
}

type Measured = typeof globalThis & { listening: Listening };

const versionButton = (page: Page, label: string) => {
  return page.getByRole('button', { name: label, exact: true });
};

async function expectHeard(page: Page, label: string): Promise<void> {
  await expect(versionButton(page, label)).toHaveAttribute('aria-pressed', 'true');
}

async function expectPressed(page: Page, name: string, pressed: boolean): Promise<void> {
  const button = page.getByRole('button', { name, exact: true });
  await expect(button).toHaveAttribute('aria-pressed', String(pressed));
}

const position = (page: Page) => {
  return page.evaluate(() => (window as unknown as Measured).listening.open.clock.position / 375);
};

/** Opens the page and waits until the first block can be played. */
async function open(page: Page): Promise<void> {
  await page.goto(LISTENING_PAGE);
  await expect(page.getByText(/Slowest engine: \d+/)).toBeVisible({ timeout: 60_000 });
}

test('the keyboard alone does everything', ONE_BROWSER, async ({ page }) => {
  await open(page);
  const { keyboard } = page;
  await keyboard.press('Space');
  await expect(page.getByRole('button', { name: 'Pause' })).toBeVisible();
  await expect.poll(() => position(page)).toBeGreaterThan(1);

  await expectHeard(page, '1');
  await keyboard.press('2');
  await expectHeard(page, '2');
  await keyboard.press('3');
  await expectHeard(page, '3');
  await keyboard.press('ArrowRight');
  await expectHeard(page, '1');
  await keyboard.press('ArrowLeft');
  await expectHeard(page, '3');
  // There is no version for this key.
  await keyboard.press('8');
  await expectHeard(page, '3');

  await keyboard.press('l');
  await keyboard.press('l');
  await expect.poll(() => position(page)).toBeGreaterThan(10);
  await keyboard.press('j');
  await expect.poll(() => position(page)).toBeLessThan(9);
  await keyboard.press('h');
  await expect.poll(() => position(page)).toBeLessThan(3);
  await keyboard.press('r');
  await expectPressed(page, 'Repeat 10 s', true);
  await keyboard.press('d');
  await expectPressed(page, 'Mono', true);
  // Nothing is alone in this block.
  await keyboard.press('s');
  await expect(page.getByRole('button', { name: 'Alone' })).toBeDisabled();

  await keyboard.press('i');
  await keyboard.press('y');
  const onThird = page.getByRole('group', { name: 'Verdict on 3' });
  await expect(onThird.getByRole('button', { name: 'yes' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(onThird.getByRole('button', { name: 'no' })).toHaveAttribute(
    'aria-pressed',
    'false',
  );
  await keyboard.press('Backspace');
  await expect(onThird.getByRole('button', { name: 'yes' })).toHaveAttribute(
    'aria-pressed',
    'false',
  );
  await keyboard.press('u');
  await keyboard.press('p');
  await expectPressed(page, 'Prefer 3', true);

  // Going on takes no time, because the next block is prepared by then.
  await expect(async () => {
    await keyboard.press('ArrowDown');
    await expect(page.getByRole('heading', { name: 'Two drones and a pair' })).toBeVisible();
  }).toPass();
  await expectPressed(page, 'Repeat 10 s', false);
  await expectPressed(page, 'Mono', true);
  await keyboard.press('s');
  await expectPressed(page, 'Alone', true);
  await expect.poll(() => position(page), { timeout: 30_000 }).toBeGreaterThan(0.5);
  await keyboard.press('k');
  await expect(page.getByRole('button', { name: 'Play' })).toBeVisible();
  await keyboard.press('ArrowUp');
  await expect(page.getByRole('heading', { name: 'Three scenes' })).toBeVisible();
});

test(
  'answers can be given with the mouse, stay after a reload, and are saved with the key',
  ONE_BROWSER,
  async ({ page }) => {
    await open(page);
    await page.getByRole('group', { name: 'Verdict on 2' }).getByText('no').click();
    // The click leaves the keyboard to the shortcuts.
    await page.keyboard.press('Space');
    await expect(page.getByRole('button', { name: 'Pause' })).toBeVisible();
    await page.keyboard.press('Space');

    // Somebody who has gone to the slider with Tab moves it with the arrow keys.
    await page.getByLabel('Volume').focus();
    await page.keyboard.press('ArrowLeft');
    await expect(page.getByLabel('Volume')).toHaveValue('0.99');
    await expectHeard(page, '1');

    // None of the letters in a remark is a shortcut.
    await page.keyboard.press('t');
    await page.keyboard.type('a bumpy melody, no');
    await expect(page.getByRole('button', { name: 'Play' })).toBeVisible();
    await expectHeard(page, '1');
    await page.keyboard.press('Escape');
    await page.keyboard.press('2');
    await expectHeard(page, '2');
    await page.getByLabel('Remark on the block').fill('All of them');

    await page.reload();
    await expect(page.getByLabel('Remark on 1')).toHaveValue('a bumpy melody, no');
    await expect(page.getByLabel('Remark on the block')).toHaveValue('All of them');
    const onSecond = page.getByRole('group', { name: 'Verdict on 2' });
    await expect(onSecond.getByText('no')).toHaveAttribute('aria-pressed', 'true');

    // Blind until asked.
    await expect(page.locator('body')).not.toContainText('Deep water');
    await page.getByRole('button', { name: 'Show which is which' }).click();
    const row = page.getByRole('listitem').filter({ hasText: 'Deep water (working-tree)' });
    const label = await row.getByRole('button').first().innerText();

    const [name, content] = await download(page, () => {
      return page.getByRole('button', { name: /Save as JSON/ }).click();
    });
    expect(name).toBe('answers.json');
    const saved = JSON.parse(content.toString()) as {
      blocks: { remark: string; versions: Record<string, unknown>[] }[];
    };
    const [scenes, drones] = saved.blocks;
    expect(scenes?.remark).toBe('All of them');
    expect(scenes?.versions).toContainEqual(
      expect.objectContaining({ label, id: 'deep', scene: 'Deep', build: 'working-tree' }),
    );
    expect(scenes?.versions[1]).toMatchObject({ label: '2', verdict: 'no' });
    // Two versions, one of them twice.
    expect(drones?.versions).toHaveLength(3);
    expect(new Set(drones?.versions.map(({ id }) => id)).size).toBe(2);
  },
);

test(
  'what is heard goes on without a gap at the same moment of every version',
  ONE_BROWSER,
  async ({ page }) => {
    await open(page);
    // Records what goes to the speakers, sample by sample.
    await page.evaluate(async () => {
      const { output } = (window as unknown as Measured).listening;
      const code = `registerProcessor('tap', class extends AudioWorkletProcessor {
      #samples = new Float32Array(this.constructor.memory);
      #at = 0;
      static memory;
      constructor({ processorOptions }) {
        super();
        this.#samples = new Float32Array(processorOptions.memory);
      }
      process([[left, right]]) {
        if (left && this.#at + 256 <= this.#samples.length) {
          this.#samples.set(left, this.#at);
          this.#samples.set(right, this.#at + 128);
          this.#at += 256;
        }
        return true;
      }
    });`;
      await output.context.audioWorklet.addModule(
        URL.createObjectURL(new Blob([code], { type: 'text/javascript' })),
      );
      const memory = new SharedArrayBuffer(20 * 48_000 * 2 * 4);
      const tap = new AudioWorkletNode(output.context, 'tap', { processorOptions: { memory } });
      output.connect(tap);
      Object.assign(window, { heard: new Float32Array(memory) });
    });

    const { keyboard } = page;
    await keyboard.press('Space');
    const SWITCHES = 40;
    for (let i = 0; i < SWITCHES; i++) {
      await keyboard.press(String(1 + ((i * 2) % 3)));
      // Now and then faster than a crossfade.
      if (i % 4 > 0) await page.waitForTimeout(20 + ((i * 37) % 200));
    }
    // The thread of the page has no part in it.
    await page.evaluate(() => {
      const end = performance.now() + 2000;
      while (performance.now() < end);
    });
    await page.waitForTimeout(500);

    const { quanta, unlike, versions, gaps } = await page.evaluate(async () => {
      const { listening, heard } = window as unknown as Measured & { heard: Float32Array };
      const { tapes, clock, ready } = listening.open;
      const gains = await ready;
      const played = clock.position - 10;
      const [left, right] = [new Float32Array(128), new Float32Array(128)];
      // The version of which a recorded quantum is an exact copy. During a crossfade there is none.
      const sourceOf = (recorded: number, quantum: number) => {
        const at = recorded * 256;
        return tapes.findIndex((tape, index) => {
          tape.read(quantum, left, right);
          const same = (x = NaN, y = NaN) => Math.abs((gains[index] ?? NaN) * x - y) < 1e-6;
          return left.every((x, i) => {
            return same(x, heard[at + i]) && same(right[i], heard[at + 128 + i]);
          });
        });
      };
      // The recording began a little before the music. Nothing was switched at the end of it.
      let first = 0;
      while (sourceOf(first + played, played) < 0 && first < 5 * 375) first++;
      const sources = Array.from({ length: played }, (_, quantum) => {
        return sourceOf(first + quantum, quantum);
      });
      return {
        quanta: played,
        unlike: sources.filter((source) => source < 0).length,
        versions: new Set(sources.filter((source) => source >= 0)).size,
        gaps: listening.state.gaps,
      };
    });
    expect(gaps).toBe(0);
    expect(quanta).toBeGreaterThan(4 * 375);
    expect(versions).toBe(3);
    // A crossfade takes six quanta. Everything else is a version at exactly this place.
    expect(unlike).toBeGreaterThan(SWITCHES);
    expect(unlike).toBeLessThanOrEqual(6 * (SWITCHES + 1));
  },
);
