# Architecture

Oriel is a Tauri 2 application. The Rust side owns every integration with
the operating system; the Svelte frontend only renders state and sends
intents back.

```
┌──────────────────────────────┐   events (JSON)   ┌──────────────────────┐
│ src-tauri (Tauri app)        │ ────────────────▶ │ src (Svelte UI)      │
│  window, tray, commands      │ ◀──────────────── │  notch, panels       │
└──────────────┬───────────────┘   invoke()        └──────────────────────┘
               │ uses
┌──────────────▼───────────────┐
│ crates/oriel-platform        │  media, clipboard, stats, share, display
│  traits + per-OS backends    │
└──────────────┬───────────────┘
               │ uses
┌──────────────▼───────────────┐
│ crates/oriel-core            │  models, settings, history, ring buffers
│  pure Rust, fully tested     │
└──────────────────────────────┘
```

## Crates

- **`oriel-core`** has no platform code and no I/O. It defines the data
  model shared with the frontend (media state, clipboard entries, stats
  samples, settings) and the logic around it (deduplication, pinning,
  search, ring buffers, formatting). Everything here is unit tested.
- **`oriel-platform`** defines small traits (`MediaProvider`,
  `ClipboardWatcher`, `StatsSampler`, `Share`, `Display`) and implements
  them per operating system behind `cfg(target_os)`. Each backend has a
  fallback so the app always builds and runs, even where a feature is
  unavailable.
- **`src-tauri`** wires the backends to Tauri: it creates and positions
  the notch window, runs the background workers, exposes commands to the
  frontend and emits events when state changes.

## Frontend

The frontend is a single Svelte 5 application. Stores subscribe to Tauri
events, components render the stores, and user actions call Tauri
commands. When the page runs outside Tauri (plain `npm run dev` in a
browser) a mock backend feeds the same stores with sample data.
