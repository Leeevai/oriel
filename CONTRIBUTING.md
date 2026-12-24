# Contributing to Oriel

Thanks for your interest in Oriel. This document explains how the project is
laid out, how to build it and what a good pull request looks like.

## Prerequisites

- Rust (stable) via [rustup](https://rustup.rs)
- Node.js 22 or newer and npm
- Platform build tools:
  - **macOS**: Xcode Command Line Tools (`xcode-select --install`)
  - **Linux**: `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev
    patchelf libgtk-3-dev build-essential`
  - **Windows**: Visual Studio Build Tools with the C++ workload and the
    WebView2 runtime (preinstalled on Windows 11)

## Building and running

```bash
npm install          # frontend dependencies and the Tauri CLI
npm run tauri dev    # run the app with hot reload
npm run tauri build  # produce installers under src-tauri/target/release/bundle
```

Open the frontend alone in a browser with `npm run dev`. Outside of Tauri it
runs against mock data, which is handy for working on the UI.

## Repository layout

| Path | Contents |
| --- | --- |
| `crates/oriel-core` | Platform-independent models and logic, fully unit tested |
| `crates/oriel-platform` | Operating-system integrations behind small traits |
| `src-tauri` | The Tauri application: window management, commands, events |
| `src` | The Svelte frontend |
| `docs` | User and developer documentation |
| `scripts` | Build helpers |

## Checks

Every pull request runs the same checks as CI:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run check
npm test
```

## Pull requests

- Keep each pull request to one reason to change.
- Commit in small, self-contained steps with imperative subjects
  ("Add clipboard search", not "Added search").
- Add or update tests next to the code you change.
- Update the documentation and `CHANGELOG.md` when behaviour changes.
- Platform-specific code lives in `crates/oriel-platform` behind a trait
  with a sensible fallback for the other platforms.

## Performance budget

Oriel must stay out of the way. Changes that add polling, timers or
animations need a justification and must respect the budgets listed in
[`docs/performance.md`](docs/performance.md).
