# Soundscape

A web page that generates endless ambient music. A Rust engine runs as WASM in the browser and natively in a command-line renderer.

@docs/domain-language.md

## Where things are decided

- `docs/feature-set.md`: what the product does.
- `docs/ux-design.md` and `docs/mocks/combined/`: how the page looks and behaves.
- `docs/design/2026-12-23-sound-engine.md`: the engine, with smaller choices in its `.decisions.md` file. Code that has to depart from the design changes the design first, with the owner's agreement.
- `docs/ideation/` and the other mocks are background, not requirements.

## Rules that are easy to break

- The composer never sees levels. A slider move changes no notes.
- Musical decisions are hashes of seed, element, time slot and purpose, in whole-number arithmetic. No running random sequence.
- All state that affects sound is in the snapshot. Nothing allocates while playing.
- On the page, nothing moves because something else changed. `docs/mocks/checks/shift.py` shows how that is tested.
- The repository is private and the published page is public. Only `web/dist` is ever published.

## Checks before a push

CI minutes are billed. Commit and merge locally as work is finished, push only at milestones that need it, and first run what CI runs:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo xtask wasm
(cd web && npm ci && npm run lint && npm run typecheck && npm test && npm run build && npm run e2e)
actionlint
```

## Commits

Conventional prefixes (`feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `chore:`, `ci:`). There are no releases: every push to `main` that passes CI is published. No AI attribution in commits, code or docs.
