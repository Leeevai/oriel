# Architecture

> Only `oriel-core` exists today. The rest of this page is the design the
> project is being built to.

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
| `oriel-draw` | Canvas, text, icons and effects | planned |
| `oriel-ui` | Widgets and panels, a pure function of state and input | planned |
| `oriel-platform` | Window, media, clipboard, stats and sharing per system | planned |
| `oriel-nowplaying` | macOS library that reads now-playing data | planned |
| `oriel` | The program that ties them together | planned |

Because the interface is a pure function, any panel can be drawn to an image
without a screen. That is how it will be tested on every system.

## Now playing on macOS

An ordinary program gets no now-playing data from current macOS. Oriel loads a
small library into `/usr/bin/perl`, which the system does allow. A prototype was
checked on macOS 27.3.1 with a test player: title, artist, album, position and
artwork arrive, and track changes arrive as notifications without polling.

Two details matter for the real implementation:

- After a track change, the first notification can lack the artwork bytes and a
  second one brings them. Keep waiting for it, and never leave the previous
  track's artwork up if it does not come.
- The helper has to serve the main dispatch queue with `dispatch_main`. With a
  plain run loop no data arrived.

Linux will use MPRIS over D-Bus, and Windows its system media transport controls.
