# Oriel on Windows

How each part of Oriel reaches Windows, and what to know about it. Oriel needs Windows 11,
or Windows 10 from version 1809 on, which nobody has tried yet. None of it needs an
administrator. [How to install it](install.md#windows) is on its own page.

Windows have their titles and tabs at the top of the screen. So the closed shape hides there
while it has nothing to show, unless you switch *Hide when idle* off.

## The window

The panel is one layered window without a frame. It is above all others, on every virtual
desktop, and in neither the taskbar nor <kbd>Alt</kbd><kbd>Tab</kbd>. A click does not
activate it, so whoever has the keyboard keeps it until a field in the panel is edited, and
gets it back afterwards.

Everything in it is drawn by `oriel-draw`. `UpdateLayeredWindowIndirect` takes the pixels,
the place and the size at once, and only the part that changed. Clicks go through wherever a
pixel is transparent. The shadow counts as outside.

While something moves, a thread waits with `DwmFlush` until the screen was drawn, and asks
for one more frame. Otherwise it sleeps. What happens later has one timer, which the system
may group with others.

Every display is drawn in its own pixels, at its own scale.

## Now playing

`GlobalSystemMediaTransportControlsSessionManager` knows every player that answers the media
keys, such as Spotify and browsers. It says when a track, a position or a state changes, so
nothing is asked in between.

- Many players have a new title first and its artwork a moment later, and until then the
  artwork is still that of the last track. Oriel does not show that. It looks again up to
  four times in three seconds.
- Of several players, it follows the one that the media keys would control, as long as that
  one plays.
- Spotify hands out covers in a frame with its logo. Oriel cuts that off.

## The clipboard

The system tells the window when something was copied. A thread of its own reads it, since
other programs can take a while to hand it over.

- A copy with `ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore` or a
  `CanIncludeInClipboardHistory` of zero, which password managers use, is skipped while
  *Skip passwords* is on.
- Files win over text, and text over pictures, when a copy has several.
- Pictures are kept as PNG files, whatever format they were copied in.
- Formatted text is kept with its formatting, up to half a megabyte for each format.

The history is in `%LOCALAPPDATA%\Oriel\clipboard\`, in a file named after the session. When
people shut Windows down, it only sleeps, so that it starts faster. A key in the registry
that it forgets when they sign out tells one session from the next. *Until the computer
restarts* therefore also ends with signing out.

## Measurements

These are the same as on [macOS](macos.md#measurements). How busy the graphics processors
and the drives are comes from the counters that the Task Manager reads too. Only
administrators can read temperatures, so for others there are none. Windows has no load
average.

## Files

- Sharing opens the window that Windows has for it, which has nearby devices and mail in it.
- Dropping onto the panel and dragging out of the shelf are the drag and drop of the shell,
  so they work with the Explorer and with any other program.
- Pictures of files and applications are those of the Explorer.
- The launcher finds what the Start menu has, also from the Microsoft Store.
- Deleting puts a file into the recycle bin.

## The mirror

Pictures come from Media Foundation, which is not loaded before the camera is turned on for
the first time. Windows does not ask. If the page says that Oriel may not use the camera,
switch *Let desktop apps access your camera* on in the privacy settings.

## The rest

- *Tray icon* adds one to the notification area. Windows hides new ones behind an arrow
  until they are dragged out of there.
- Shortcuts are registered with `RegisterHotKey`. The settings say if another program has
  one already.
- *Open at login* is an entry below `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
  The Task Manager can switch it off, and Oriel sees that.
- Oriel rests while the computer sleeps, its screens are dark, or it is locked.
- The battery is read every thirty seconds, and at once when Windows says that the charger
  came or went.
- The taskbar says when an application takes a whole screen. The panel hides while *Hide in
  full screen* is on, and comes back for a shortcut.
- With *Where I work*, Windows says when another window comes to the front or was moved.
  Where the pointer is, Oriel only asks for a shortcut.
- With *Announce the volume*, Windows tells when the volume or the device for sound changes.
  It still shows its own display too.
- A click elsewhere is seen with raw input, only while the panel is open. Touching the
  screen elsewhere does not close it.
- `oriel.exe` has no console, so a terminal does not wait for what it says. `oriel.cmd` in
  the folder `bin` does, and is the one to use there. Scripts and other programs can start
  either of them.
- There is no way to read the calendar of Windows. Links and files work.
