# Contributing to Oriel

You need stable Rust from [rustup](https://rustup.rs). On macOS, also install the
Xcode Command Line Tools.

Every change has to pass what CI runs:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

- Make each commit one small idea that builds on its own, with an imperative
  subject such as "Add clipboard search".
- Put tests next to the code, and update the documentation with it.
- Explain the cost of any new timer, polling or animation. See the
  [performance targets](docs/performance.md).
