# Architecture

Oriel is one native program, written in Rust. It draws its own interface in software and
hands finished pixels to the window system. There is no webview, no GUI framework and no GPU
code.

- [Why there is no webview](#why-there-is-no-webview)
- [The crates](#the-crates)
- [From something that happens to pixels](#from-something-that-happens-to-pixels)
- [Drawing](#drawing)
- [Screen readers](#screen-readers)
- [Threads](#threads)
- [Now playing on macOS](#now-playing-on-macos)
- [Files and commands](#files-and-commands)
- [How it is tested](#how-it-is-tested)

## Why there is no webview

The first plan was a webview. The same empty panel of 620 by 260 points was measured both
ways on an Apple silicon Mac mini with macOS 27.3.1, counting the physical footprint of
every process it started.

| Approach | Processes | Memory |
| --- | --- | --- |
| Webview | 4 | 48 MB |
| Native window showing a bitmap | 1 | 17 MB |

Low memory is a hard requirement, so the interface is drawn natively.

## The crates

| Crate | What it does |
| --- | --- |
| `oriel-core` | Models and logic: settings, clipboard history, timers, counters, calendar, search, calculations. No files, no windows |
| `oriel-draw` | Draws shapes, text, icons and pictures into a buffer of pixels |
| `oriel-ui` | Widgets, pages, the panel and how it moves. It turns state and events into pixels and actions |
| `oriel-platform` | Windows, clipboard, media, measurements and everything else that is different on each system |
| `oriel-nowplaying` | The library that reads what plays on macOS |
| `oriel` | The program that ties them together, with its files and commands |
| `xtask` | Chores for people who work on Oriel: pictures, measurements, the page of settings |

Each crate only uses those above it in the table. The first three work without any window
system. `helpers/translate.swift` is the only part that is not Rust, since only Swift can
ask macOS for translations.

## From something that happens to pixels

`oriel-platform` has two sides. The program is a `Handler`, which is told what happens. The
system is a `Host`, which the program asks for things.

1. The system says something: the pointer moved, a track changed, a measurement is there.
2. `App` in `oriel` changes its `State`. That is the one place with everything that can be
   seen.
3. `Shell` in `oriel-ui` gets the event and the state. It runs the page that is open once to
   find out what the event means. A click may change something in the page, or become an
   `Action`, such as copying something, which `App` then has done by the `Host`.
4. If pixels are different now, those areas are painted again, and only they are handed to
   the window system.

A page is a function that runs from top to bottom. It says what is where, and is told right
away whether that was clicked. This is the button of the stopwatch:

```rust
if ui.button("stopwatch-toggle", right, label, tone) {
    panel.actions.push(Action::Timer(Command::ToggleStopwatch));
}
```

What has to be known from one frame to the next, such as how far something has moved, is in
the `Memory` of the interface and not in the page. What is not drawn any more is forgotten.

### When it draws

Never by itself. Whatever moves or counts asks for its next frame, with the time and the
area: a second hand for the next second, a movement for the next frame. Between these times
the program sleeps, and the system may group its wake-ups with others.

One rule keeps this right: a wish for a frame is only gone when its pixels were painted, so
whatever is painted has to ask again. Movements end exactly where they should, and then stop
asking.

The window is only as large as what is seen in it. The memory for its pixels is given back
when the panel closes.

## Drawing

`oriel-draw` draws into a plain buffer of pixels. It is quick because it avoids work, and
not because it uses the GPU, which would keep more memory in use and wake up more hardware
than a small panel is worth.

- Straight edges sit on whole pixels, so only corners need smoothing. The four corners of a
  shape are measured once and kept as small tiles.
- A canvas has an area that needs drawing, and everything outside of it is skipped. Moving a
  progress bar costs a few rows of pixels.
- Laid out text, glyphs, icons and pictures scaled to their size are kept while they are in
  use, and dropped when the panel closes.
- Inter comes with the program. Installed fonts are only looked up once a character shows up
  that Inter does not have, or when you choose another typeface.

## Screen readers

Pixels say nothing to a screen reader, so a page can also be run to write down what is on
it, in place of drawing it. The result is `Spoken`: a list of parts, each with what it is,
its name, its value and where it is. The widgets write themselves down, and what the pointer
is told when it rests on an icon is its name here, too. A page only adds what neither says:

```rust
ui.about(id, |part| part.more = "Something is over".into());
```

What somebody does with a screen reader comes back as `Event::Wished`, which a widget takes
like a click, a key or typed text. A test runs all pages and complains about whatever can be
reached with <kbd>Tab</kbd> and has no name, or the same id as something else. `cargo xtask
heard` prints what a screen reader finds on each of them.

`oriel-platform` translates `Spoken` for the system. On macOS and Windows,
[AccessKit](https://accesskit.dev) does the larger part of that. On Linux, the program
speaks AT-SPI itself, over the library for D-Bus that it has anyway, because the adapter
there would have made it a fifth larger.

Nobody who has no screen reader pays for this:

- The first question about the window makes the adapter, and only then is anything written
  down. On Windows, the library for this is loaded at that moment, too.
- On Linux, the program connects to the bus of the screen readers once the desktop says that
  there are any. It does not start that bus.
- After that, it is written down again when something has changed, ten times a second at
  most.
- When nobody has asked for two minutes and no screen reader runs, all of it goes.

## Threads

The main thread takes events and draws. Whatever may take long has a thread of its own,
which sleeps while there is nothing to do, and answers with a `Message`:

- measurements, only while something shows them
- what plays, with its artwork, which is decoded there too, so that an old one never comes
  after a new one
- the clipboard on Windows and Linux, where another program may take its time to hand
  something over
- files: everything that Oriel writes and removes, and the notes and copies that it reads.
  That happens in the order of the changes, on a thread that is gone once nothing is left to
  do. The settings, the notes and the copies each have one of their own. If a file changes
  again before its turn has come, only the last text is written. What is deleted from the
  clipboard is erased first. When Oriel quits, it waits until everything is written and
  erased, but for nothing that is only read, and not for a disk that does not answer
- files for the shelf: they can be on another computer that does not answer
- copied pictures: they are written to files there, with a small copy for the list, and
  whatever was copied after one waits for it
- the calendar, calendar links, translations, notes, pictures of files, the list of
  applications, the question for the newest version
- the camera, only while somebody looks into the mirror

## Now playing on macOS

macOS has not given ordinary programs any now-playing data since version 15.4. But it still
gives it to programs that are part of the system. So Oriel starts `/usr/bin/perl`, and has
it load a small library: `oriel-nowplaying`. This technique comes from
[mediaremote-adapter](https://github.com/ungive/mediaremote-adapter).

The library is told when something changes, so nothing is asked in between. It writes one
line of JSON for every change and, when the artwork is new, its bytes right after the line.
Commands such as `next` go the other way, on its input. It ends together with Oriel.

Three details matter:

- After a track change, the first report can come without artwork, and a second one brings
  it. Oriel waits for that one, and never leaves the artwork of the last track there if it
  does not come.
- One new track is six notifications or more. The library waits for 30 ms after the first
  one, and asks once.
- The helper has to serve the main dispatch queue with `dispatch_main`. With a plain run
  loop, no data arrived.

The other systems have interfaces that everybody may use: [MPRIS on
Linux](linux.md#what-plays) and [media sessions on Windows](windows.md#now-playing).

## Files and commands

Everything is kept in [readable files](guide.md#where-your-things-are), as JSON or Markdown.
A file is written some seconds after something in it changed, or when Oriel ends, and always
as a whole: what was in it stays until the new text is complete.

A command such as `oriel next` is handed to the Oriel that runs already, through a socket in
a folder that only you can open, or a named pipe on Windows that only you can use.

## How it is tested

Because the interface is a function of state and events, all of it runs without a screen.
Tests move a pointer that does not exist, press keys, let time pass, and look at the pixels.
CI runs them on all three systems.

`xtask` draws the pictures in this documentation in the same way, which makes a change of
the look easy to see. [Contributing](../CONTRIBUTING.md#tools) has the whole list.

What only the real systems can show was tried on real desktops, with a real pointer and
keyboard that scripts moved: windows, the clipboard of other programs, players, files that
are dragged, full screens, sleep.
