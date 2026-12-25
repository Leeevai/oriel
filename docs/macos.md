# Oriel on macOS

How each part of Oriel reaches macOS, and what that costs. None of it asks for
a permission: Oriel never needs Accessibility, screen recording or input
monitoring.

## The window

The panel is a borderless, non-activating `NSPanel` one level above the menu
bar, on every space, including those of full-screen applications. It never
takes the keyboard unless a text field in it is being edited. Everything in it
is drawn by `oriel-draw` into a bitmap that a Core Animation layer shows.

## Now playing

Current macOS gives an ordinary program no now-playing data. Oriel loads a
small library into `/usr/bin/perl`, which the system does allow, and reads what
it writes. [The architecture](architecture.md#now-playing-on-macos) has the
details.

## The clipboard

There is no notification for a change of the pasteboard, so Oriel asks for its
change count every three quarters of a second, with a tolerance of a quarter
second, so the system can group the wake-up with others. Only when the count
changed is anything read.

- A copy marked `org.nspasteboard.TransientType` is not kept.
- A copy marked `org.nspasteboard.ConcealedType`, which password managers use,
  is skipped while *Skip passwords* is on.
- Files win over text, and text over pictures, when a copy has several.
- Pictures are kept as PNG files, named by their content, with a small copy for
  the list.

The history is written to `~/Library/Application Support/Oriel/clipboard/`
in a file named after the boot of the computer, so it survives an update of
Oriel and goes with a restart. *Until deleted* uses one file for ever, and
*Until Oriel quits* writes nothing.

## Measurements

Nothing is measured while nothing shows it. When the panel opens on a page
with measurements, a thread starts reading the CPU, the memory, the network
and, every tenth time, the disks, at the interval set in the settings. The
busiest processes are only counted on the stats page, and temperatures only
when they are shown. When the panel closes, or the computer sleeps or is
locked, the thread lets its instruments go.

The battery is read every thirty seconds, and only reported when it changed.

## Files

- AirDrop uses `NSSharingService`, which opens the system's own window.
- Dragging out of the shelf starts an `NSDraggingSession` with the files'
  icons, so they can go to any application or to the Finder.
- Dropping onto the panel is `NSDraggingDestination`, with file URLs only.
- Opening a file asks `NSWorkspace`, like a double click in the Finder.

## The rest

- The menu bar icon is an `NSStatusItem` with a template image, drawn by
  `oriel-draw` so it follows the menu bar's colours.
- Shortcuts are registered with Carbon's hot keys through the `global-hotkey`
  crate, which needs no permission.
- *Open at login* uses `SMAppService`, the list in System Settings. It only
  works when Oriel runs from its bundle, as the release does.
- Sleep, waking, the screen going dark and the lock are workspace and
  distributed notifications. Oriel rests through them.
- An application that takes the whole screen is found with the window list
  of Core Graphics: a window at layer zero with the screen's exact frame. The
  panel hides while *Hide in full screen* is on, and comes back for a
  shortcut or the menu bar.
- A click anywhere else is seen by a global mouse monitor, which needs no
  permission for mouse buttons, and closes the panel.
- Haptic feedback is `NSHapticFeedbackManager`, which only trackpads answer.
