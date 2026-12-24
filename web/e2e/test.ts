import { test as base } from '@playwright/test';

export { expect, type Page } from '@playwright/test';

/** For tests whose outcome does not depend on the browser: only Chromium runs them. */
export const ONE_BROWSER = { tag: '@one-browser' };

/** For tests in real time that CI runs too, before it publishes the page. */
export const GATE = { tag: '@gate' };

/** Playwright's test, without sound from the speakers. Playwright itself only mutes Chromium. */
export const test = base.extend({
  context: async ({ context, browserName }, use) => {
    if (browserName !== 'chromium') await context.addInitScript(muteSpeakers);
    await use(context);
  },
});

/** The same for pages that write files. WebKit has private files only in a profile on disk. */
export const testWithFiles = test.extend({
  context: async ({ context, browserName, playwright, viewport }, use, testInfo) => {
    if (browserName !== 'webkit') {
      await use(context);
      return;
    }
    const folder = testInfo.outputPath('profile');
    const onDisk = await playwright.webkit.launchPersistentContext(folder, { viewport });
    await onDisk.addInitScript(muteSpeakers);
    await use(onDisk);
    await onDisk.close();
  },
});

/** Runs in the page: what goes to the speakers passes through a gain of 0. */
export function muteSpeakers(): void {
  const mutes = new WeakMap<BaseAudioContext, GainNode>();
  // eslint-disable-next-line @typescript-eslint/unbound-method -- the proxy passes `this` on
  AudioNode.prototype.connect = new Proxy(AudioNode.prototype.connect, {
    apply(connect, from: AudioNode, to: [AudioNode]) {
      const { context } = from;
      if (to[0] !== context.destination) return Reflect.apply(connect, from, to) as unknown;
      let mute = mutes.get(context);
      if (!mute) {
        mute = new GainNode(context, { gain: 0 });
        mutes.set(context, mute);
        Reflect.apply(connect, mute, to);
      }
      Reflect.apply(connect, from, [mute]);
      return to[0];
    },
  });
}
