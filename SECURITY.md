# Security

## Report a problem

Please do not open a public issue for security problems. Use [private vulnerability
reporting](https://github.com/Leeevai/oriel/security/advisories/new) instead. You will get
an answer within a few days, and a fix as soon as possible. Only the latest release gets
fixes.

## What Oriel stores

Everything is in [folders of your own](docs/guide.md#where-your-things-are) that other users
of the computer cannot open. Nothing is encrypted, so any program that runs as you can read
it, like most of your files.

- **What you copied**, until the computer restarts. *Keep* in the settings changes that to
  *Until Oriel quits*, which writes nothing, or to *Until deleted*.
- What password managers mark as secret is not kept. *Ignored apps* are never looked at. A
  password that is not marked, such as one copied from a text file, is kept like any other
  text. Delete it with <kbd>⌘</kbd><kbd>⌫</kbd>, or <kbd>Ctrl</kbd><kbd>⌫</kbd> elsewhere.
- Settings, notes, timers, counters, the list of files on the shelf, and which apps you
  start often.

## What Oriel loads

Oriel has no server, counts nothing, reports nothing and does not look for updates. It
connects to others only for these things, and always through `curl`, or `wget` for artwork:

| What | When |
| --- | --- |
| Calendar links | You added one. It is read again every 30 minutes |
| A translation server | You entered its address. It gets the texts that you translate |
| Artwork | On Linux, when a player gives a link instead of a picture |

Websites, searches and calls open in your browser. On macOS, the system may load languages
when you ask it to.

## What Oriel can do

- It runs as you and never needs an administrator. It asks macOS for nothing but the calendar
  and the camera, and only when you click on the button for that.
- The camera is on while you look into the mirror, and off when you turn to another page or
  the panel closes. Its pictures are shown, but neither stored nor sent.
- On macOS, a helper inside `/usr/bin/perl` reads what plays. [The
  architecture](docs/architecture.md#now-playing-on-macos) says why. It can read titles and
  artwork, and tell players to go on, pause or seek.
- [Commands](docs/command-line.md) reach a running Oriel through a socket or a named pipe
  that only you can open. They can change settings, control players and put files on the
  shelf, but not read what you copied.
