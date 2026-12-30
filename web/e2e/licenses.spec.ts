import { PAGE } from '../playwright.config';
import { expect, test } from './test';

test('the licenses of npm packages and crates are published beside the page', async ({
  request,
}) => {
  const licenses = await (await request.get(`${PAGE}licenses.txt`)).text();
  expect(licenses).toContain('Copyright (c) Meta Platforms, Inc. and affiliates.');
  expect(licenses).toContain('Copyright (c) 2019 Carl Lerche');
  expect(licenses).toMatch(/Used by the Rust standard library, .*tonemill .*wasm-bindgen/);
});
