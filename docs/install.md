# Install Oriel

- [macOS](#macos)
- [Linux](#linux)
- [Windows](#windows)
- [New versions](#new-versions)
- [Build it yourself](#build-it-yourself)
- [Checksums](#checksums)

Every file is on the page of the [latest
release](https://github.com/Leeevai/oriel/releases/latest).

## macOS

Oriel needs macOS 14 or newer, on Apple silicon or Intel.

### With one command

```bash
curl -fsSL https://raw.githubusercontent.com/Leeevai/oriel/main/packaging/install.sh | sh
```

[The script](../packaging/install.sh) downloads the latest release, compares its checksum,
copies `Oriel.app` into your applications and starts it. It also makes [the command
`oriel`](command-line.md#where-it-is) for the terminal, and says where that is. Run it again
to update.

### By hand

1. Open the `.dmg` file and drag Oriel into *Applications*.
2. Start Oriel. macOS says that it was not opened, since Apple could not verify it. Click
   *Done*.
3. Open *System Settings* and *Privacy & Security*, scroll down, and click *Open Anyway*.

This is [Apple's way](https://support.apple.com/en-us/102445) to open any application that
Apple has not looked at. Being looked at takes a paid account for developers, which Oriel
does not have. macOS asks only once for each version.

One command does the same. It takes away the mark that a browser left on the application:

```bash
xattr -dr com.apple.quarantine /Applications/Oriel.app
```

### After an update

macOS asks again whether Oriel may see your calendar and use the camera, as soon as you want
to. Without a signature from Apple, every version is another application to it. Everything
else stays as it was, also what you copied.

### Remove it

Switch *Open at login* off in the settings, click on *Quit* below, and move Oriel to the
trash. Your notes and settings are in `~/Library/Application Support/Oriel`. The command
`oriel` is a small file of its own, which `which oriel` finds. Delete it, too.

## Linux

Oriel needs a desktop with X11 or Wayland on a computer with an x86-64 or ARM64 processor,
and a system that is not older than Ubuntu 22.04 or Debian 12. [What to know about each
desktop](linux.md#desktops) is on its own page.

### Debian, Ubuntu and their relatives

```bash
sudo apt install ./oriel_*.deb
```

`sudo apt remove oriel` takes it away again.

### Every other distribution

```bash
curl -fsSL https://raw.githubusercontent.com/Leeevai/oriel/main/packaging/install.sh | sh
```

[The script](../packaging/install.sh) downloads the latest release, compares its checksum
and puts Oriel below `~/.local`. Or unpack the archive yourself and run `./install.sh` in
it, or `sudo ./install.sh /usr/local` for everybody. `./install.sh remove` takes it away
again.

Oriel needs `libxkbcommon`, `libxkbcommon-x11` and `libxcb`, which desktops have already.

## Windows

Oriel needs Windows 11, or Windows 10 from version 1809 on.

1. Unpack the `.zip` file into a folder of its own, such as `%LOCALAPPDATA%\Programs\Oriel`.
2. Start `oriel.exe`. Windows warns about programs that few people have used yet: click on
   *More info*, then on *Run anyway*.
3. Switch on *Open at login* in the settings if you want to have it every day.

To remove it, switch that off again, click on *Quit* below, and delete the folder.

## New versions

Oriel does not look for new versions by itself. There are two ways to hear of them:

- *Look now*, below the general settings, asks GitHub once.
- *Look for new versions*, one of these settings, asks once a day. It is off at first.

When there is one, a dot is on the gear at the top of the panel, and the settings have a
link to what is new. Where one command installs Oriel, that is there to be copied, since it
also updates. For packages, and on Windows, get the new file from the link. [What GitHub
learns from this](../SECURITY.md#what-oriel-loads) is on the page about security.

## Build it yourself

You need Rust 1.95 or newer from [rustup](https://rustup.rs), which `rustup update stable`
brings up to date, and on a Mac the Command Line Tools from `xcode-select --install`.

| System | Command | What you get |
| --- | --- | --- |
| macOS | `packaging/macos/bundle.sh quick` | `target/Oriel.app` |
| Linux | `packaging/linux/package.sh` | An archive and a package in `target/dist` |
| Windows | `packaging\windows\package.ps1` | An archive in `target\dist` |

An application that you have built yourself starts without any question. Translations on a
Mac need the tools of Xcode 26 or newer. Older ones build everything else.

## Checksums

`SHA256SUMS` in every release has the checksum of every file. Put it next to what you
downloaded:

```bash
shasum -a 256 --ignore-missing -c SHA256SUMS
```

On Windows, compare it with what this says:

```powershell
Get-FileHash .\Oriel-*-windows-*.zip
```
