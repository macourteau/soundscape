# Releasing the command-line program

`.github/workflows/release.yml` looks once a day whether the program has changed since the last release. If it has, and CI is green for the last commit on `main`, the workflow releases that commit. The page has no part in this: every merge into `main` that passes CI publishes it.

The repository variable `RELEASE_ENABLED` turns releases on:

```sh
gh variable set RELEASE_ENABLED --body true
gh variable delete RELEASE_ENABLED   # and off
```

## What counts as a change

- a file of a crate that the program is built from, except its integration tests in `tests/`
- the root `Cargo.toml`, or `.cargo/config.toml`
- another version of a library in the program

Every file of the engine counts, even if a commit only changes a comment or a unit test in it. The version of the engine, which replay files name, is computed from the sources of `crates/engine` and `crates/sound` and from the version of Tonemill.

A change to the page, the documents, the workflow or the Rust version releases nothing by itself. It is in the next release.

## The version

The first release has the version in the root `Cargo.toml`. After that, the commits since the last tag decide it. Each is a pull request, with its title as the subject and its description as the body:

| Most important commit                                  | Before 1.0.0  | From 1.0.0    |
| ------------------------------------------------------ | ------------- | ------------- |
| Breaking (`feat!:`, or `BREAKING CHANGE:` in the body) | 0.1.4 → 0.2.0 | 1.1.4 → 2.0.0 |
| `feat:`                                                | 0.1.4 → 0.2.0 | 1.1.4 → 1.2.0 |
| Any other                                              | 0.1.4 → 0.1.5 | 1.1.4 → 1.1.5 |

A release never has a lower version than `Cargo.toml`, so raising it there to 1.0.0 is how to get to 1.0.0. Otherwise that number stays as it is. The workflow passes the version to the build in `SOUNDSCAPE_VERSION`, and commits nothing.

`cargo xtask release` prints the version that the current commit would get, or nothing if no release is due.

## What a run does

1. It decides whether a release is due. If CI has never run for the last commit, which happens after an automatic merge, the run starts it, and the next day's run can release the commit.
2. It builds the program on six systems.
3. One job signs the programs for macOS and has Apple notarize them. Another signs those for Windows. Both verify the signatures.
4. It makes the archives and `SHA256SUMS`.
5. On each of the six systems, it unpacks the archive, verifies the signature again, checks the version and renders 20 seconds. The notes have to be the same everywhere.
6. It attests where the files were built, then creates the tag and the release with all files.

A run that fails before the last step publishes nothing, and the next day's run tries again. Running an old one again fails if a later version is out. If creating the release fails, a draft can remain on the releases page. Delete it.

## The trial

After changing the workflow, a script in `script/release/` or a credential, run everything but the last step, with the real credentials. It needs neither a change to the program nor a green CI:

```sh
gh workflow run release.yml --ref main -f trial=true
```

The artifact `release` of the run holds what would have been published. Anyone signed in to GitHub can download it for a week.

Without `-f trial=true`, the same command makes a release that is due without waiting for the next day.

## Credentials

They are secrets of two environments that only `main` can use. The jobs that name one compile nothing and never run the program. Neither environment may have required reviewers, because a run would then wait for them every day.

| Environment | Secret | What it is |
| --- | --- | --- |
| `release-macos` | `MACOS_CERTIFICATE_P12_BASE64`, `MACOS_CERTIFICATE_P12_PASSWORD` | The _Developer ID Application_ certificate with its key, and the password of that file. It expires in May 2031 |
|  | `APPLE_API_KEY_P8_BASE64`, `APPLE_API_KEY_ID`, `APPLE_API_ISSUER_ID` | The App Store Connect key that submits programs for notarization |
|  | `APPLE_TEAM_ID` | The team that the certificate has to be of |
| `release` | `AZURE_CLIENT_ID`, `AZURE_TENANT_ID`, `AZURE_SUBSCRIPTION_ID` | The identity that can sign with one certificate profile of Azure Artifact Signing. They are not secret: the identity trusts the environment `release` of this repository, and there is no password |

Replace one with `gh secret set NAME --env ENVIRONMENT`, which reads the value from standard input, and then run the trial.

Microsoft's validation of the signer's identity ends after a year, and signing for Windows stops with it. Renew it in the Azure portal.

## What to update by hand

- jsign, with its checksum, in `script/release/sign-windows.sh`
- the checksums of Apple's two certificates in `script/release/sign-macos.sh`, which expire in 2031 and 2035
- Microsoft's root certificate in `script/release/`, which expires in 2045
- the text of musl's licenses in `xtask/src/musl-COPYRIGHT`, when Rust moves to another version of musl

GitHub turns off the schedule of a public repository after 60 days without activity. `gh workflow enable release.yml` turns it on again.
