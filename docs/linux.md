# Oriel on Linux

Where Oriel works, what to know about each desktop, and how its parts reach the system.
Nothing in it needs root. [How to install it](install.md#linux) is on its own page.

## Desktops

| Desktop | How it is shown | Tried | What to know |
| --- | --- | --- | --- |
| KDE Plasma | Wayland | Yes | The panel is always behind windows that fill the screen |
| Sway and labwc | Wayland | Yes | [Shortcuts](#shortcuts) belong into their own configuration |
| GNOME | X11 through XWayland | Yes | A click on the empty desktop does not close a panel that has the keyboard |
| Openbox, i3 and other sessions with X11 | X11 | Yes | Shortcuts that the window manager uses itself cannot be had |
| Hyprland, River, Wayfire and others with layer-shell | Wayland | No | As with Sway |
| COSMIC | Wayland | No | The clipboard history needs `COSMIC_DATA_CONTROL_ENABLED=1` in the environment |

Windows have their titles and tabs at the top of the screen. So the closed shape hides there
while it has nothing to show, unless you switch *Hide when idle* off. On GNOME it covers the
clock of the top bar and shows the time in its place.

There is no support for input methods yet, such as those for Chinese or Japanese. Letters
with accents and dead keys work.

## Programs it works with

Oriel needs `libxkbcommon`, `libxkbcommon-x11` and `libxcb`, which desktops have already. It
uses these if they are there:

| Program | For |
| --- | --- |
| `curl` or `wget` | Artwork that players only have as a link |
| `curl` | Calendar links and the server that translates |
| `canberra-gtk-play`, `pw-play`, `paplay` or `ffplay` | The sound when a timer is over |
| LocalSend, Packet, KDE Connect, `bluetooth-sendto` or `bluedevil-sendfile` | Sending files |

## Shortcuts

In X11 sessions Oriel registers its shortcuts itself, and the settings say if another
program has one already.

In Wayland sessions only the desktop can do that. Oriel asks for them through the portal for
global shortcuts, which Plasma, GNOME and Hyprland have, and the desktop may ask you.
Elsewhere, let the compositor run a [command](command-line.md). For Sway, that is:

```
bindsym $mod+space exec oriel toggle
bindsym $mod+Shift+v exec oriel show clipboard
exec oriel
```

The last line starts Oriel with the session. *Open at login* does the same on desktops that
read the autostart folder.

## The window

With Wayland, the panel is a surface of `wlr-layer-shell` above all others. It leaves clicks
through wherever nothing is drawn. Compositors without that protocol, such as GNOME, have no
place for a panel like this one. There, Oriel is a window for X11 that no window manager
touches, which works through XWayland as well.

A click beside the open panel closes it and also reaches what is there. Some compositors,
labwc among them, only give the keyboard to a panel that keeps it for itself. There, the
first click beside it only closes the panel.

Everything in it is drawn by `oriel-draw` into shared memory, at the scale of the screen,
also in between whole numbers. Only what has changed is handed over. While something moves,
frames come in step with the screen. Otherwise nothing runs.

## What plays

Players say what they play over D-Bus, in a way that is called MPRIS. Spotify, VLC, Firefox,
Chromium, mpv with its plugin, and many others do. Oriel is told when something changes, and
asks for the position only then. Of several players, it follows the one that began to play
last.

Artwork is a file or a link. It is loaded once for each track, while everything else goes
on. If it is not there yet, Oriel looks again after one second, and after five more.

## The clipboard

- With Wayland it is read through `ext-data-control` or its older sister from wlroots, which
  exist for programs like this one.
- With X11 the server says when another program owns the clipboard, and Oriel asks that
  program for what is in it.

Copies that password managers mark with `x-kde-passwordManagerHint` are skipped while *Skip
passwords* is on. *Until the computer restarts* goes by the boot ID of the kernel.

## Measurements

They come from `/proc` and `/sys`, and only while something shows them. Temperatures need a
sensor that the kernel knows. How busy the graphics processor is can be read for AMD, and
for some others.

## The mirror

Pictures come straight from the camera's device, such as `/dev/video0`, as YUYV, NV12 or
JPEG. Desktops give people access to it when they sign in. Elsewhere, your user may have to
be in the group `video`. Another program that uses the camera keeps it for itself.

## Screen readers

Oriel speaks AT-SPI itself. It connects to the bus of the screen readers while the desktop
says that they are switched on, which is `org.a11y.Status`, and does not start that bus. If
Orca says nothing on the panel, look whether *IsEnabled* there is on. On Wayland, no program
knows where its window is on the screen, so places count from the corner of the display.

## The rest

- Applications are the `.desktop` files, and their icons come from the icon theme.
- *Tray icon* uses `StatusNotifierItem`. GNOME needs an extension to show it.
- *Open at login* is a file in `~/.config/autostart`.
- Files that are deleted go into the trash of the desktop.
- Oriel rests while the computer sleeps or its screen is locked, which `logind` and the
  screen saver say.
- The battery is read every thirty seconds, and at once when UPower says that the charger
  came or went.
- The compositor or window manager says when an application takes the whole screen. The
  panel hides while *Hide in full screen* is on, and stays away when you work on another
  screen. A shortcut or the icon brings it back. Where nobody says so, as on KDE Plasma, the
  panel is always behind such an application, and so is the notice about a low battery. Sway
  does not say which screen it is. So the one that the application was on counts, and every
  screen for one that starts like that.
- With *Where I work*, the window manager or compositor says which window is in front. In an
  X11 session, Oriel also asks where the pointer is when you use a shortcut. Wayland tells
  that to nobody, but new windows come up on the screen where you work, so Oriel looks where
  an invisible one does. KDE Plasma says nothing about other windows: there, the panel only
  goes along when you use a shortcut. On GNOME, Oriel only hears of windows that use X11.
- With *Announce the volume*, PulseAudio or PipeWire tells when the volume or the device
  changes, through its socket. For PipeWire that takes `pipewire-pulse`, which desktops
  have. A server on another computer is not asked.
- The calendar only reads links and files. There is no common calendar on Linux.
