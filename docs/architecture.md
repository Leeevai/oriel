# Architecture

> The crates marked as planned do not exist yet. What this page says about them
> is the design the project is being built to.

Oriel is one native Rust program. It draws its own interface in software and
hands finished frames to the window system. There is no webview and no GUI
framework.

## Why no webview

The first plan was a webview. The same empty 620 by 260 point panel was
measured both ways on an Apple silicon Mac mini with macOS 27.3.1, counting
the physical footprint of every process it started.

| Approach | Processes | Memory |
| --- | --- | --- |
| Webview | 4 | 48 MB |
| Native window showing a bitmap | 1 | 17 MB |

Low memory is a hard requirement, so the interface is drawn natively.

## Crates

| Crate | Role | State |
| --- | --- | --- |
| `oriel-core` | Models and logic, no I/O | written |
| `oriel-draw` | Canvas, text, icons and effects | written |
| `oriel-ui` | Widgets and panels, a pure function of state and input | written |
| `oriel-platform` | Window, media, clipboard, stats and sharing per system | macOS written |
| `oriel-nowplaying` | macOS library that reads now-playing data | written |
| `oriel` | The program that ties them together | started |

Because the interface is a pure function, any panel can be drawn to an image
without a screen. That is how it will be tested on every system.

## Drawing

`oriel-draw` draws into a plain buffer of pixels. It is quick because it avoids
work rather than because it uses the GPU, which would keep more memory in use and
wake up more hardware than a small panel is worth.

- Straight edges sit on whole pixels, so only corners need smoothing. The four
  corners of a shape are measured once and kept as small tiles.
- A canvas has an area that needs drawing, and everything outside of it is
  skipped. Moving a progress bar costs a few rows of pixels.
- Laid out text, glyphs, icons and pictures scaled to their size are kept while
  they are in use, and dropped when the panel closes.
- Inter comes with the program. Installed fonts are only looked up once a
  character shows up that Inter does not have.

## Now playing on macOS

An ordinary program gets no now-playing data from current macOS. Oriel loads a
small library into `/usr/bin/perl`, which the system does allow. A prototype was
checked on macOS 27.3.1 with a test player: title, artist, album, position and
artwork arrive, and track changes arrive as notifications without polling.

The library is `oriel-nowplaying`, loaded into `/usr/bin/perl` by `oriel-platform`.
It writes one line of JSON for every change and, when the artwork is new, its
bytes right after the line. Commands go the other way on its input. The
technique of loading a library into perl comes from mediaremote-adapter.

Two details matter for the implementation:

- After a track change, the first notification can lack the artwork bytes and a
  second one brings them. Keep waiting for it, and never leave the previous
  track's artwork up if it does not come.
- The helper has to serve the main dispatch queue with `dispatch_main`. With a
  plain run loop no data arrived.

Linux will use MPRIS over D-Bus, and Windows its system media transport controls.
