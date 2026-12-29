# Contributing

Reports of bugs and of music that sounds wrong are welcome, and so are pull requests: instruments, scenes, ways to generate music, better mixing and mastering, fixes. For something large, open an issue first, so that we can agree on the direction before you spend much time on it.

## Build and test

[`README.md`](README.md) says what to install, how to run the page and the command-line program, and what each folder holds. [`AGENTS.md`](AGENTS.md) lists the checks, under "Checks before a pull request". Run them before you open a pull request. `script/format` formats every file, and `script/format --check` says which ones are not formatted. It needs Python 3 with pip, and `npm ci` in `web` first.

A fix comes with a test that fails without it, a feature with a test of what it does.

## Before you change something

`AGENTS.md` also says which document decides what, and lists the rules that are easy to break. If your change departs from one of those documents, change the document in the same pull request and say why. The words in [`docs/domain-language.md`](docs/domain-language.md) have fixed meanings in code and text.

After a change to the engine, listen to it. Tests do not hear whether something sounds good. [`docs/working-on-the-sound.md`](docs/working-on-the-sound.md) shows how to compare versions, and is written for people who know sound and not this code.

## Pull requests

Every change reaches `main` through a pull request, which becomes one commit. Its title is the subject of that commit, and its description is the body.

Start the title with `feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `chore:` or `ci:`. The prefix decides the version of the next release of the command-line program: `feat:` raises the second number, everything else the third. Mark a change that breaks what people rely on, such as an option or the format of a file, with `!` before the colon (`feat!:`). Titles appear in the release notes, so write them for people who use the program. Smaller pull requests are easier to review and to hear, but one may address several concerns if they belong together.

## License

[`README.md`](README.md#license) has the terms for contributions.
