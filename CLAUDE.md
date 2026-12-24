# Soundscape

A web page that generates endless ambient music. A Rust engine runs as WASM in the browser and natively in a command-line renderer.

@docs/domain-language.md

## Where things are decided

- `docs/feature-set.md`: what the product does.
- `docs/ux-design.md`: how the page looks and behaves.
- `docs/design/2026-12-23-sound-engine.md`: the engine, with smaller choices in its `.decisions.md` file. Code that has to depart from the design changes the design first, with the owner's agreement.

## Rules that are easy to break

- The composer never sees levels. A slider move changes no notes.
- Musical decisions are hashes of seed, element, time slot and purpose, in whole-number arithmetic. No running random sequence.
- All state that affects sound is in the snapshot. Nothing allocates while playing.
- On the page, nothing moves because something else changed. `web/e2e/steady.spec.ts` tests it.
- The repository and the published page are public. No personal details and no machine paths go into a commit. Only `web/dist` is published as the page.

## Checks before a push

Commit and merge locally as work is finished, and push at milestones. Run all of this before a push. CI runs the same, except that it takes a small part of the browser tests, in Chromium only (`npm run e2e:ci`):

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
(cd web && npm ci && npm run lint && npm run typecheck && npm test && npm run build && npm run e2e)
actionlint
```

## Commits

Conventional prefixes (`feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `chore:`, `ci:`). Every push to `main` that passes CI publishes the page. The command-line program is released once a day if it has changed, in a version that the prefixes decide, with the subjects as release notes: see `docs/releasing.md`. No AI attribution in commits, code or docs.
