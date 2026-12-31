import { PAGE } from '../playwright.config';
import { SIZES } from './scripted';
import { expect, ONE_BROWSER, test } from './test';

test('the licenses of npm packages and crates are published beside the page', async ({
  request,
}) => {
  const licenses = await (await request.get(`${PAGE}licenses.txt`)).text();
  expect(licenses).toContain('Copyright (c) Meta Platforms, Inc. and affiliates.');
  expect(licenses).toContain('Copyright (c) 2019 Carl Lerche');
  expect(licenses).toMatch(/Used by the Rust standard library, .*tonemill .*wasm-bindgen/);
});

for (const [name, viewport] of Object.entries(SIZES)) {
  test(`a ${name} page names Tonemill below everything else`, ONE_BROWSER, async ({ page }) => {
    await page.setViewportSize(viewport);
    await page.goto(PAGE);
    const link = page.getByRole('link', { name: 'powered by Tonemill' });
    await expect(link).toHaveAttribute('href', 'https://github.com/tonemill-dev/tonemill');
    // Music goes on while the listener looks at it.
    await expect(link).toHaveAttribute('target', '_blank');
    await link.click({ trial: true });

    const bottoms = await page.locator('main :is(button, select, input)').evaluateAll((all) =>
      all
        .filter((control) => control.checkVisibility({ visibilityProperty: true }))
        // On a narrow page these stay at the bottom of the window.
        .filter((control) => !control.closest('footer, [inert], .play, .back'))
        .map((control) => control.getBoundingClientRect().bottom + scrollY),
    );
    const box = await link.evaluate((element) => {
      const { top, bottom } = element.getBoundingClientRect();
      return { top: top + scrollY, bottom: bottom + scrollY };
    });
    expect(box.top).toBeGreaterThanOrEqual(Math.max(...bottoms) - 0.5);
    expect(box.bottom).toBeLessThanOrEqual(
      await page.evaluate(() => document.documentElement.scrollHeight),
    );
  });
}
