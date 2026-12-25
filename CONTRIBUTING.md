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
