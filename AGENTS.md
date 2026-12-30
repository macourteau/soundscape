# Soundscape

A web page that generates endless ambient music. A Rust engine runs as WASM in the browser and natively in a command-line renderer.

Before working here, read what the words of this project mean: @docs/domain-language.md

## Where things are decided

- `docs/feature-set.md`: what the product does.
- `docs/ux-design.md`: how the page looks and behaves.
- `docs/working-on-the-sound.md`: start here to change how it sounds. What it should sound like, where to change what, how to compare versions, and what the tests protect.
- `docs/design/2026-12-23-sound-engine.md`: the music, the session and the programs around them.
- `docs/design/2026-12-27-soundscape-on-tonemill.md`: the sound, which a graph of nodes makes.

Smaller choices are in the `.decisions.md` file of each design. Code that has to depart from a design changes the design first, with the owner's agreement.

## Rules that are easy to break

Behind each rule stands what checks it.

- The composer never sees levels. Moving a slider changes no notes, except to or from zero, which switches the element. (The type `MusicalControls`, `crates/engine/tests/scene_change.rs`)
- Musical decisions are hashes of seed, element, time slot and purpose, in whole-number arithmetic. No running random sequence. (Only care)
- All state that decides notes is in the composer's state. (`crates/engine/tests/composition.rs`)
- Neither the composer nor a node of the graph allocates while it works. (`composing_allocates_nothing` in `crates/engine/tests/composer.rs`, the `nothing_allocates` tests in `crates/sound`) The performer may, when it sends notes, curves and edits to the graph. That does no harm, because a Worker computes the sound about 200 ms ahead, and the browser's audio callback only copies what is finished. (Only care)
- On the page, nothing moves because something else changed. (`web/e2e/steady.spec.ts`)
- The repository and the published page are public. No personal details and no machine paths go into a commit. (Only care) Only `web/dist` is published as the page. (`.github/workflows/ci.yml`)

## Checks before a pull request

Run all of this first. CI runs the same, except that it takes a small part of the browser tests, in Chromium only (`npm run e2e:ci`):

```sh
(cd web && npm ci)
script/format --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
(cd web && npm run lint && npm run typecheck && npm test && npm run build && npm run e2e)
actionlint
```

`script/format` formats everything: Rust, TypeScript, CSS, HTML, JSON, YAML, Markdown, TOML, Python and shell scripts. Do not format by hand, or with another version of a formatter.

## Commits and pull requests

Nothing is committed to `main` directly: every change goes through a pull request, which becomes one commit with the title as its subject and the description as its body. Its title has a conventional prefix (`feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `chore:`, `ci:`). Every merge that passes CI publishes the page. The command-line program is released once a day if it has changed, in a version that the prefixes decide, with the titles as release notes: see `docs/releasing.md`.
