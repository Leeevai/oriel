# Oriel on macOS

How each part of Oriel reaches macOS, and what that costs. Oriel needs macOS 14 or newer, on
Apple silicon or Intel. [How to install it](install.md#macos) is on its own page.

Oriel never asks for Accessibility, screen recording or input monitoring. It may ask for
your calendar and for the camera, and only when you click on the button for that.

## The window

The panel is a borderless `NSPanel` one level above the menu bar, on every space. A click on
it does not activate it, so whatever has the keyboard keeps it until a field in the panel is
edited, and gets it back afterwards. Clicks go through wherever the panel is transparent.

Everything in it is drawn by `oriel-draw` into memory that the window server shows without
copying it. While something moves, a `CADisplayLink` asks for frames in step with the
display, up to its highest rate. The window and its pixels change in one transaction. When
the movement is over, the link stops and nothing runs any more.

## Now playing

macOS has not given ordinary programs any now-playing data since version 15.4. Oriel loads a
small library into `/usr/bin/perl`, which the system does allow, and reads what it writes.
[The architecture](architecture.md#now-playing-on-macos) has the details.

On macOS 26, Music has no artwork for the system when it plays a file that it has only just
added, for instance after a double-click. Oriel shows a note instead, and the artwork from
the next time on. Songs that are in the library already always have theirs.

## The clipboard

There is no notification for a change of the pasteboard, so Oriel asks for its change count
every three quarters of a second, and lets the system group that with other wake-ups. Only
when the count is different is anything read, a tenth of a second later. Programs clear the
pasteboard first, which is all that counts, and fill it after that. While there is nothing
on it, Oriel looks again, for six seconds at most. When the panel opens, it looks at once,
so that something you have only just copied is there.

- A copy marked `org.nspasteboard.TransientType` is not kept.
- A copy marked `org.nspasteboard.ConcealedType`, which password managers use, is skipped
  while *Skip passwords* is on.
- Files win over text, and text over pictures, when a copy has several.
- Pictures are kept as PNG files, named by their content, with a small copy for the list.
- They are read with the older functions below AppKit, which would keep a large one in
  memory until something else is copied.
- Formatted text is kept with its formatting, up to half a megabyte for each format.

The history is in `~/Library/Application Support/Oriel/clipboard/`, in a file named after
the boot of the computer. So it survives an update of Oriel and goes with a restart. *Until
deleted* uses one file for ever, and *Until Oriel quits* writes nothing.

## Measurements

Nothing is measured while nothing shows it. When something does, a thread reads the
processor, the memory and the network at the interval in the settings, and the disks at
every tenth time.

- The busiest apps are only counted while the stats page is open. Only their running time is
  read, and only for programs of your own.
- Temperatures come from the sensors of the chip, which are read in turns, since each takes
  a millisecond.
- How busy the graphics processor and the drives are is in the IO registry.
- The battery is read every thirty seconds, and only reported when it changed.

When the panel closes, or the computer sleeps or is locked, the thread lets its instruments
go.

## Files

- AirDrop uses `NSSharingService`, which opens the system's own window.
- Dragging out of the shelf starts an `NSDraggingSession`, so files can go to any
  application or to the Finder.
- Dropping onto the panel is `NSDraggingDestination`, with file URLs only.
- Pictures of files come from Quick Look, as in the Finder.
- Deleting puts a file into the trash.

## The calendar

Events come from EventKit. macOS asks you first, when you click on the button for it on the
calendar page. Oriel only reads them, and reads them again when the system says that
something changed.

[After an update](install.md#after-an-update), macOS asks again, and until the next start it
goes on saying that nobody was asked. So Oriel remembers the answer. When you come back to
the page, it asks the system once more, which shows no second question but knows whether you
changed your mind.

## The mirror

Pictures come from an `AVCaptureSession`, in the smallest size that is large enough. A
thread of its own cuts them to the shape of the mirror, and only the newest one is ever
kept. AVFoundation is not loaded before the camera is turned on for the first time. macOS
asks you then, and shows its green light while the camera is on.

## Translations

Only Swift can ask macOS for a translation, so a small program in the bundle does it:
`helpers/translate.swift`. It starts with the first text and ends half a minute after the
last one. It needs macOS 26, and the languages have to be loaded in *System Settings* under
*General*, *Language & Region*, *Translation Languages*. The button *Get languages* leads
there. Tools older than Xcode 26 do not know that part of macOS and leave it out.

## The rest

- The menu bar icon is an `NSStatusItem` with a template image, so it has the colours of the
  menu bar.
- Shortcuts are registered with Carbon's hot keys, which need no permission. They go by the
  letter on the key, also on French and German keyboards.
- *Open at login* uses `SMAppService`, the list in System Settings.
- Oriel rests while the computer sleeps, the display is dark, or it is locked.
- An application that takes the whole screen is found in the window list of Core Graphics.
  The panel hides while *Hide in full screen* is on, and comes back for a shortcut or the
  menu bar.
- Clicks somewhere else, which close the panel, are seen by a global monitor for mouse
  buttons. That needs no permission.
- Haptic feedback comes from `NSHapticFeedbackManager`, which only trackpads answer.
- Oriel ends properly when it is told to by `kill`, by a logout or by
  <kbd>Ctrl</kbd><kbd>C</kbd> in the terminal: what was changed is written first.
