# Security policy

## Supported versions

Only the latest release receives security fixes.

## Reporting a vulnerability

Please do not open a public issue for security problems. Use GitHub's
private vulnerability reporting on the repository ("Security" tab,
"Report a vulnerability"). You will get an acknowledgement within a few
days and a fix or mitigation as soon as possible.

## Scope notes

- Oriel reads the system clipboard to build its history. The history is
  kept in memory and, optionally, on disk in the user's application data
  folder. It never leaves the machine.
- On macOS, Oriel talks to the private MediaRemote framework through a
  small helper loaded by `/usr/bin/perl`. The helper only reads
  now-playing metadata and sends transport commands.
- Oriel makes no network requests of its own.
