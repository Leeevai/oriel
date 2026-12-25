<div align="center">

<img src="packaging/linux/oriel.png" width="96" alt="">

# Oriel

**Music, clipboard, files, stats and more, in the notch at the top of your screen.**

Free, open source, and written in Rust. For macOS, Linux and Windows.

[Install](docs/install.md) · [Guide](docs/guide.md) · [Settings](docs/settings.md) ·
[Command line](docs/command-line.md)

<img src="docs/images/demo.webp" width="660" alt="Oriel opens at the top of the screen, plays another track, searches the clipboard history and closes again">

</div>

On a Mac with a notch, Oriel sits in the notch. Everywhere else it draws one, or an island
if you like that better. Point at it and it opens. Move away and it is gone. Apart from
that, it runs hidden: there is no icon in the Dock, the taskbar or the menu bar.

## What it does

- **Now playing.** Whatever plays, in Spotify, Music, a browser or a podcast app: its
  artwork, which changes with every track, the time, and buttons to go on or back. The panel
  takes its colours from the artwork.
- **Clipboard history.** Everything you copied since the computer started, without a limit:
  text, links, colours, code, pictures and files. Search it, see all of a copy with
  <kbd>Space</kbd>, pin what you need often, and copy it with or without formatting.
- **Shelf.** Drag files to the notch and pick them up again somewhere else. Drop them on
  AirDrop to send them.
- **Stats.** Processor, memory, graphics, disks, network, battery, power, temperature and
  the busiest apps, as bars, rings, graphs or numbers.
- **Launcher.** Press <kbd>⌃</kbd><kbd>⇧</kbd><kbd>O</kbd> and type: apps, calculations,
  units, bookmarks, a search on the web.
- **And** a calendar with a button to join calls, a mirror to look into before them, notes
  in plain text files, countdowns, a stopwatch, rounds of work and breaks, counters for
  water and habits, days until a date, and translations.

<table>
<tr>
<td><img src="docs/images/clipboard.webp" alt="The clipboard history"></td>
<td><img src="docs/images/stats.webp" alt="Processor, memory, network and other measurements"></td>
</tr>
<tr>
<td><img src="docs/images/shelf.webp" alt="The shelf with files, and a place for AirDrop"></td>
<td><img src="docs/images/calendar.webp" alt="A month with events"></td>
</tr>
<tr>
<td><img src="docs/images/launcher.webp" alt="The launcher"></td>
<td><img src="docs/images/timers.webp" alt="Countdowns, a stopwatch and rounds of work"></td>
</tr>
</table>

[The guide](docs/guide.md) shows every page.

## Make it yours

Twelve themes and more than 150 [settings](docs/settings.md): colours, borders, glow, fonts,
the size and shape of the notch, how it moves, which pages there are, what they show, and
shortcuts for all of it. Every change can be seen right away.

<img src="docs/images/themes.webp" alt="The twelve themes">

## With a screen reader

VoiceOver, Narrator and Orca read everything on the panel, press its buttons and fill in its
fields. They also say what comes by itself, such as a timer that is over. [What works, and
what does not](docs/guide.md#screen-readers)

## Light

Oriel runs all day, so it draws only when something changes, and measures only what you look
at.

| | Share of one processor core |
| --- | --- |
| Closed, nothing plays | below 0.1% |
| Closed, music plays | 0.1 to 0.6% |
| Open, music plays | 0.2 to 1.0% |
| Open, with all measurements | 0.9 to 2.7% |

It needs 8 to 14 MB of memory when it starts, and 10 to 35 MB after much use. On a Mac, the
helper that reads what plays takes 4 MB more. The *Activity Monitor* calls it `perl`.

[How that is measured, and what makes it so](docs/performance.md)

## Install

**macOS** 14 or newer, and most **Linux** desktops:

```bash
curl -fsSL https://raw.githubusercontent.com/Leeevai/oriel/main/packaging/install.sh | sh
```

**Windows** 11, or 10 from version 1809 on: unpack the archive of the [latest
release](https://github.com/Leeevai/oriel/releases/latest) and start `oriel.exe`.

[The page about installing](docs/install.md) has everything else: a disk image for the Mac,
a package for Debian and Ubuntu, how to do it by hand, and what macOS and Windows ask
because Oriel is not signed by a known company.

## Good to know

- Oriel sends nothing about you anywhere. [What it does load](SECURITY.md#what-oriel-loads)
  are links that you gave it, and artwork that a player on Linux only has as a link.
- Translations need macOS 26 or newer, or a server with LibreTranslate.
- The system calendar can only be read on macOS. Elsewhere, use calendar links.
- On Linux, some things depend on [the desktop](docs/linux.md#desktops).

## Take part

[Bugs](https://github.com/Leeevai/oriel/issues) and
[ideas](https://github.com/Leeevai/oriel/discussions) are welcome.
[Contributing](CONTRIBUTING.md) says how to build Oriel and look at what you changed, and
[the architecture](docs/architecture.md) how it works.

Oriel is under the [MIT license](LICENSE). Inter, which it draws text with, is under the
[SIL Open Font License](crates/oriel-draw/assets/Inter-LICENSE.txt), and the icons from
[Phosphor](https://phosphoricons.com) are under the [MIT
license](crates/oriel-draw/assets/Phosphor-LICENSE.txt).
