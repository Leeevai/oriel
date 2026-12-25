# Contributing to Oriel

Bugs, ideas and changes are all welcome. For something large, ask in the
[discussions](https://github.com/Leeevai/oriel/discussions) first, so that nobody works for
nothing.

## Build it

You need Rust 1.95 or newer from [rustup](https://rustup.rs). `rustup update stable` brings
the one that you have up to date. On macOS, also install the Command Line Tools with
`xcode-select --install`. Linux and Windows need nothing else.

```bash
cargo run -p oriel
```

`oriel --trace` says what it hears and does. On macOS, `packaging/macos/bundle.sh quick`
makes an application, which the calendar, translations and *Open at login* need.

## Tools

Oriel can draw itself without a window, so most changes can be looked at right away:

| Command | What it does |
| --- | --- |
| `cargo xtask looks` | Draws the panel in more than a hundred situations into `target/looks` |
| `cargo xtask looks DIR stats` | Only those whose names begin with `stats` |
| `cargo xtask heard` | Writes what a screen reader finds in the same situations |
| `cargo xtask limits` | Draws every page with every number at its smallest and largest |
| `cargo xtask film` | Draws every movement as a strip of frames |
| `cargo xtask frames` | Measures how long every frame of every movement takes |
| `cargo xtask pacing` | Plays the movements in a window, and says how evenly frames come |
| `cargo xtask shots`, `demo` | Draw the pictures and the film of this documentation |
| `cargo xtask docs` | Writes [the page about settings](docs/settings.md) from the code |
| `cargo xtask icon` | Draws the icon for every system |

`frames` and `pacing` only say something with `--release`: `cargo run --release -p xtask --
frames`.

## Before you send a change

CI runs these on all three systems, and checks that the oldest Rust that `Cargo.toml` names
is new enough:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

- Make each commit one small idea that builds on its own, with an imperative subject such as
  "Add clipboard search".
- Hold what can be seen against the [rules for look and movement](docs/design.md).
- Put tests next to the code. [Bench and Desk](crates/oriel-ui/src/bench.rs) click, type and
  let time pass without a window.
- Update the documentation, and add a line to the [changelog](CHANGELOG.md).
- Say what a new timer, measurement or movement costs. Nothing may run while it cannot be
  seen. [Performance](docs/performance.md) has the numbers of today.
- A new setting needs a help text in `crates/oriel-core/src/settings.rs`. The page of
  settings, the command line and the documentation follow from that.

## Make a release

1. Set the version in `Cargo.toml`, run `cargo update --workspace --offline`, and give the
   changelog a section for it.
2. Commit that, and wait until CI is green.
3. Push a tag such as `v1.2.3`. The [release workflow](.github/workflows/release.yml) builds
   everything and publishes it with the text from the changelog.

Started by hand, the same workflow only builds.

### Sign it for macOS

Without a signature that Apple knows, macOS refuses to open Oriel at first and takes every
version for another application. Signing takes a membership in the [Apple Developer
Program](https://developer.apple.com/programs/), and these secrets of the repository, under
*Settings*, *Secrets and variables*, *Actions*:

| Secret | What it is |
| --- | --- |
| `MACOS_CERTIFICATE` | A certificate of the kind *Developer ID Application* with its key, exported from *Keychain Access* as a `.p12` file, and written as text by `base64 -i FILE` |
| `MACOS_CERTIFICATE_PASSWORD` | The password that the file was exported with |
| `NOTARY_KEY` | The text of a `.p8` file: a key for the *App Store Connect API*, from *Users and Access*, *Integrations* |
| `NOTARY_KEY_ID` | The ID of that key |
| `NOTARY_ISSUER` | The issuer ID above the list of keys. The key of a single person has none |

As soon as they are there, the release workflow signs the application with the hardened
runtime, has Apple's notaries look at it, and staples their answer to it and to the image.
Without them, it does what it did before. Nothing of this was tried with a real account
yet, so start the workflow by hand first. When it works, [the page about
installing](docs/install.md#by-hand) has to say less.
