<div align="center">

<img src="packaging/linux/oriel.png" width="96" alt="">

# Oriel

**Music, clipboard, files, stats and more, in the notch at the top of your screen.**

Free, open source, and written in Rust. For macOS, Linux and Windows.

[Install](docs/install.md) · [Guide](docs/guide.md) · [Settings](docs/settings.md) ·
[Command line](docs/command-line.md)

<img src="docs/images/demo.webp" width="660" alt="Oriel opens at the top of the screen, plays the next track, shows the stats, takes a picture onto the shelf, finds a link in the clipboard history, calculates in the launcher and closes again">

</div>

On a Mac with a notch, Oriel sits in the notch. Everywhere else it draws one at the top of
the screen, or a floating island: a Dynamic Island for your desktop. Point at it and it
opens. Move away and it closes. On Windows and Linux, it hides until it has something to
show. There is no icon in the Dock, the taskbar or the menu bar.

## Install

**macOS** 14 or newer, and most **Linux** desktops:

```bash
curl -fsSL https://raw.githubusercontent.com/Leeevai/oriel/main/packaging/install.sh | sh
```

**Windows** 11: unpack the archive of the [latest
release](https://github.com/Leeevai/oriel/releases/latest) and start `oriel.exe`. Windows 10
from version 1809 on should work too, but nobody has tried it yet.

Neither Apple nor Microsoft knows who made Oriel, because that takes a paid account. They ask
before they open a file from a browser. [The page about installing](docs/install.md) shows
what to click, and has a disk image for the Mac and a package for Debian and Ubuntu.

## What it does

- **Now playing.** Whatever plays, in Spotify, Music, a browser or a podcast app: the
  artwork, which changes with every track, the time, and buttons to pause and skip. The
  panel takes its colours from the artwork.
- **Clipboard history.** Everything you copied since the computer started, without a limit:
  text, links, colours, code, pictures and files. Search it, preview it with
  <kbd>Space</kbd>, pin what you need often, and use it with or without formatting.
- **Shelf.** Drag files to the notch and pick them up again somewhere else. On a Mac, drop
  them on AirDrop to send them.
- **Stats.** Processor, memory, graphics, disks, network, battery, power, temperature and
  the busiest apps, as bars, rings, graphs or numbers.
- **Launcher.** Press <kbd>⌃</kbd><kbd>⇧</kbd><kbd>O</kbd>, or
  <kbd>Win</kbd><kbd>Alt</kbd><kbd>O</kbd> on Windows and Linux, and type: apps,
  calculations, units, bookmarks, web search.
- **And more.** A calendar with a button to join calls, a camera mirror to check yourself
  first, notes in plain text files, countdowns, a stopwatch, a Pomodoro timer, counters for
  water and habits, days until a date, and translations.

<table>
<tr>
<td><img src="docs/images/clipboard.webp" alt="The clipboard history"></td>
<td><img src="docs/images/launcher.webp" alt="The launcher"></td>
</tr>
<tr>
<td><img src="docs/images/stats.webp" alt="Processor, memory, network and other measurements"></td>
<td><img src="docs/images/calendar.webp" alt="A month with events"></td>
</tr>
<tr>
<td><img src="docs/images/shelf.webp" alt="The shelf with files, and a place for AirDrop"></td>
<td><img src="docs/images/timers.webp" alt="Countdowns, a stopwatch and a Pomodoro timer"></td>
</tr>
</table>

[The guide](docs/guide.md) shows every page.

## Light

Oriel runs all day, so it draws only when something changes, and measures only what you look
at.

| | Share of one processor core |
| --- | --- |
| Closed, nothing plays | below 0.1% |
| Closed, music plays | 0.1 to 0.8% |
| Open, music plays | 0.2 to 1.4% |
| Open, with all measurements | 0.8 to 3.3% |

It needs up to 14 MB of memory when it starts, and up to 35 MB in use on a MacBook. On a Mac,
the *Activity Monitor* also lists `perl` with 4 MB. macOS lets only its own programs see what
plays, so [a small helper](docs/architecture.md#now-playing-on-macos) runs inside that one.

[How we measured, on which computers, and why it stays low](docs/performance.md)

## Make it yours

Twelve themes and more than 150 [settings](docs/settings.md): colours, borders, glow, fonts,
the size and shape of the notch, how it moves, which pages there are, what they show, and
shortcuts for all of it. Changes show instantly.

<img src="docs/images/themes.webp" alt="The twelve themes">

## Private

There is no account, no telemetry and no server. Oriel goes online only for calendar links
and a translation server that you enter, for artwork that a player on Linux has as a link,
and to look for a new version if you want that. [Everything it
loads](SECURITY.md#what-oriel-loads)

Your clipboard history stays on your disk until the computer restarts, and it is not
encrypted. What password managers mark as secret is not kept.

## Good to know

- VoiceOver, Narrator and Orca read everything on the panel, press its buttons and announce
  events, such as a finished timer. [What works, and what does
  not](docs/guide.md#screen-readers)
- Translations need macOS 26 or newer, or a server with LibreTranslate.
- The system calendar can only be read on macOS. Elsewhere, use calendar links.
- On Linux, some things depend on [the desktop](docs/linux.md#desktops).

## Contributing

[Bugs](https://github.com/Leeevai/oriel/issues) and
[ideas](https://github.com/Leeevai/oriel/discussions) are welcome.
[Contributing](CONTRIBUTING.md) says how to build Oriel and look at what you changed, and
[the architecture](docs/architecture.md) how it works.

Oriel is under the [MIT license](LICENSE). Inter, which it draws text with, is under the
[SIL Open Font License](crates/oriel-draw/assets/Inter-LICENSE.txt), and the icons from
[Phosphor](https://phosphoricons.com) are under the [MIT
license](crates/oriel-draw/assets/Phosphor-LICENSE.txt).
