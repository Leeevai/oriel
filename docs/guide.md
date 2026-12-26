# Using Oriel

Oriel is a small shape at the top of your screen. On a Mac with a notch it sits in the
notch, and everywhere else it draws one. It shows what is going on, and opens when you point
at it.

- [Open, close and move around](#open-close-and-move-around)
- [The closed shape](#the-closed-shape)
- [The pages](#the-pages)
- [Settings and themes](#settings-and-themes)
- [Keys](#keys)
- [Where your things are](#where-your-things-are)

## Open, close and move around

- **Open** it by pointing at the shape, or with <kbd>⌃</kbd><kbd>⇧</kbd><kbd>O</kbd> on a
  Mac and <kbd>Win</kbd><kbd>Alt</kbd><kbd>O</kbd> elsewhere. A pointer that only passes on
  its way along the menu bar does not open it.
- **Close** it by moving away, by clicking somewhere else, or with <kbd>Esc</kbd>. It stays
  open while you type or drag something. After a shortcut, it also stays until the pointer
  has been on it.
- **Go to another page** with its icon at the top, or by swiping sideways.
- **Right-click** files, copies, notes, applications and counters for everything that can be
  done with them.

If you would rather click than point, change *Open with* in the settings of the panel. The
shape can also be [an island](settings.md#panel) with some distance to the edge.

Oriel has no icon in the Dock, the taskbar or the menu bar. The gear in the panel leads to
the settings, and *Quit* is below the general ones. If you start Oriel once more while it
runs, the panel opens. Would you like an icon with a menu after all? Switch on *Menu bar
icon*, or *Tray icon* on Windows and Linux.

## The closed shape

![What the closed shape can show](images/closed-shapes.webp)

By itself it shows the artwork of what plays, the next countdown, and how many files are on
the shelf. Below it, notices appear for a moment: a new track, an event that begins soon, a
countdown that is over, or how full the battery is when the charger comes or goes. When only
20% of it is left, and again at 10%, a notice says so, in full screen as well. Both levels
are in the settings of the panel. So is *Announce the volume*, which is off at first: it
shows a bar when the volume changes, and the name of the device when the sound moves to your
headphones or away from them.

*Left when closed* and *Right when closed* in the settings add more to it: the time, the
date, the next event, the battery, or what the processor, memory, network and disks are
doing. The shape never covers more than a third of the menu bar, nor more than the open panel.
When something does not fit, the title goes first, then the last of what you added, then the
number of files.

With more than one screen, *Screen* in the settings of the panel says which one it is on.
*Where I work* takes it along to the screen with the window that you use, and a shortcut
opens the panel there, or where the pointer went since.

If the shape is in your way, switch on *Hide when idle*. Then it is only there when it has
something to show. `oriel hide` and a shortcut of your choice take it off the screen
altogether.

## The pages

You decide which pages there are, and in which order: *Pages* in the settings of the panel.
Where there is no room for all of their icons, such as beside a notch, the others are in the
menu of “…”.

Click on an icon with the right button to pin its page, or to hide it. Pinned pages come
first and always keep their icon. *Pinned pages* in the settings has their order.

On a MacBook, *Page icons* puts the row below the notch, where there is room for more of
them. A panel that is too narrow for six icons beside the notch does so by itself.

### Home

![The home page](images/home.webp)

What plays, in whichever app: Spotify, Music, a browser, a podcast player. The artwork
changes with the track, and the panel takes its colours from it. Click on the artwork to go
to the app. Drag the bar to go somewhere else in the track.

Next to it are the measurements you choose, as bars, rings, graphs or numbers. While nothing
plays, the page shows the time and your next event.

### Shelf

![The shelf](images/shelf.webp)

A place for files on their way somewhere.

- Drag files to the shape, and it opens for them. Let go, and they stay there.
- Drag them out again into any folder or app. *Clear after use* takes them off the shelf at
  the same time.
- Drop them on *AirDrop*, or click there, to send them to someone nearby. On Windows this
  opens the window for sharing. On Linux it hands the files to LocalSend, KDE Connect or
  Bluetooth, whichever is installed.

The files stay where they are. The shelf only remembers them. That is why a picture in a web
page or an attachment in a mail has to be saved before it can go there.

### Clipboard

![The clipboard history](images/clipboard.webp)

Everything you copied since the computer started, without a limit. Links, colours, code,
email addresses, pictures and files are recognized. <kbd>⌃</kbd><kbd>⇧</kbd><kbd>V</kbd>
opens this page from anywhere, on other systems <kbd>Win</kbd><kbd>Alt</kbd><kbd>V</kbd>.

- Type to search, or choose one kind with the icons.
- A click or <kbd>Enter</kbd> copies something again, with its formatting. With <kbd>⇧</kbd>
  it goes without.
- <kbd>Space</kbd> shows all of what is chosen: long texts with their lines, pictures,
  colours, and files with their sizes. The arrow keys go on to the next entry, and
  <kbd>Space</kbd> or <kbd>Esc</kbd> closes it. *Preview* after a right-click does the same.
- Rest the pointer on an entry to see more of one that does not fit into its row.
- Pin what you need often. Pinned things stay when you clear the history.
- *Undo* brings back what you deleted, for eight seconds. After that, or when Oriel quits, it
  is gone from the disk too.
- *Keep* in the settings says for how long: until Oriel quits, until the computer restarts,
  or until you delete it.

What password managers mark as secret is not kept.

### Launcher

![The launcher](images/launcher.webp)

Press the shortcut and type. You do not have to open this page first.

| Type | To get |
| --- | --- |
| `saf` | Applications whose names have these letters |
| `80 + 10%`, `20% off 80`, `sqrt(16) * 3`, `sin(90°)` | The result, ready to be copied |
| `0x1f`, `255 in hex` | Numbers with another base, also in `binary` and `octal` |
| `10 km in miles`, `72 °F`, `5 ft 11` | Other units |
| `tea 4 min` | A countdown |
| `translate good morning` | The page for translations, with the text |
| `github.com`, `192.168.1.1` | The website |
| `someone@example.org` | A new mail |
| `closed width`, `theme snow`, `quit` | Settings, themes and commands of Oriel |
| Anything else | A search on the web |

Bookmarks are names with a link, such as `Mail mail.example.org`. If a link has `%s` in it,
its name starts a search: with `Wiki en.wikipedia.org/w/index.php?search=%s`, type `wiki
lighthouse`.

### Calendar

![The calendar](images/calendar.webp)

A month, and what happens on its days. Events come from

- the calendar of your Mac, once you allow it, or
- links, which most online calendars have in their settings, and files that end in `.ics`.

Some minutes before something begins, Oriel says so. If it is a call, there is a button to
join it.

### Notes

![Notes](images/notes.webp)

Text files in a folder, which other programs can open too. The first line is the title of a
note. *Folder* in the settings puts them somewhere else, such as a folder that is
synchronized. If a note was changed on another device while you wrote in it here, both texts
stay: the other one becomes a note of its own, with *other version* in the name of its file.
On a narrow panel, *Notes* above the text leads to the list.

What you type can say how it looks, as in Markdown:

| You type | It is |
| --- | --- |
| `# Plan` | a heading |
| `- tea`, `1. tea` | an item of a list, and <kbd>Enter</kbd> begins the next one |
| `- [ ] tea` | an item with a box to tick |
| `> so they said` | a quote |
| `**bold**`, `*italic*`, `~~struck~~` | words that stand out |
| `` `code` `` | code, and so is what is between two lines with ` ``` ` |
| `---` | a line across the note |
| `[words](https://…)`, `https://…` | a link, which opens with <kbd>⌘</kbd> or <kbd>Ctrl</kbd> and a click |

The files stay plain text. *Show Markdown* in the settings shows them as they are.

### Stats

![The stats page](images/stats.webp)

Processor, memory, disks, network, graphics, battery, power, temperature and the busiest
apps. Choose which ones you see, their colours, and how graphs are drawn. For the network and
the disks, ↓ is what comes in or is read, and ↑ what goes out or is written. Nothing is
measured while nothing shows it.

### Timers

![Timers](images/timers.webp)

Countdowns with a name, a stopwatch with laps, and work in rounds with breaks. What is left
can be seen beside the closed shape. A countdown that is over comes first, then the one that
ends next, and what is paused comes last.

Type how long it takes or until when, and what it is for. While you type, the field says how
it reads that:

| Type | To get |
| --- | --- |
| `Tea 4 min`, `4:30`, `1 h 20`, `half an hour`, `2 days` | So long |
| `25` | Minutes |
| `Lunch at 12:30`, `until 3pm`, `tomorrow at 9` | Until then |

### Counters

![Counters](images/counters.webp)

Type what you want to count. While you type, the field says how it reads that:

| Type | To get |
| --- | --- |
| `Water 8 glasses` | A goal for every day |
| `Steps 10 000` or `Steps 10k` | The same for a large one |
| `Water 1.5 l by 0.25` | A goal in steps |
| `Books 12 in total` | A goal that does not begin again every day |
| `Push-ups` | A number without a goal |
| `Trip 14 Feb 2027` | The days until then |
| `Birthday 14 Feb` | The same, every year |

Dates can also be written like `14.2.27`, `2027-02-14`, `next Friday` or `in 30 days`. One
like `3/5/2027` is read in the order of your system, or in the one that *Dates* in the
settings has.

### Translate

![Translations](images/translate.webp)

Type or paste a text, or translate what you copied last with a shortcut. From macOS 26 on,
the system translates, and nothing leaves your Mac. Languages have to be loaded once in the
system settings. On other systems, a server with
[LibreTranslate](https://libretranslate.com) does it. Enter its address in the settings.

### Mirror

![The mirror](images/mirror.webp)

See how you look before a call. The camera turns on when you click, and off as soon as you
turn to another page or the panel closes. Nothing that it sees is kept or sent.

The buttons on the picture swap left and right, take another camera and turn it off. In the
settings, the picture can be a photo or round, and come closer. *Turn on by itself* saves
the click.

## Settings and themes

![The settings](images/settings.webp)

The gear at the top right leads to more than 150 [settings](settings.md). Type there to find
one by what it does. Every change can be seen right away, and one click sets it back.

Is the panel too wide for you, or the closed shape? *Width* goes down to about half of what
it is at first, and *Closed width* to little more than a dot. While you change one of them,
the panel shows itself in its new size and place, open or closed, and only the slider stays
where it is. The eye next to it shows both in turn.

The twelve themes set colours, borders and glow together. Everything can be changed
afterwards.

A click on a colour opens a picker below it. Pull on the area for how strong and how bright
the colour is, and on the bar for its hue, or take one of the colours at the bottom. The
panel follows at once. You can also type a colour: `#ff9f0a`, `fa0`, `rgb(255, 159, 10)` or
`orange`.

![The twelve themes](images/themes.webp)

How the panel moves is up to you, too. It can grow out of its closed shape, slide down from
the edge of the screen, zoom, unfold or fade, and it can go back in each of these ways. The
pages slide, push each other away, zoom or fade. Look for *Opening*, *Closing* and *Changing
pages* in the section *Appearance*. As soon as you choose something there, the panel shows
what it looks like.

Oriel follows the wishes you have told your system: with less motion, things do not fly
around, and with more contrast, text and borders stand out more. It also writes times,
dates and numbers as your system does. *Clock*, *Dates* and *Numbers* in the general
settings change that.

## Keys

These work in every app. Change them in the settings, or add more: for every page, the
player, and to translate what you copied. On Linux, <kbd>Win</kbd> is called Super.

| Mac | Windows and Linux | |
| --- | --- | --- |
| <kbd>⌃</kbd><kbd>⇧</kbd><kbd>O</kbd> | <kbd>Win</kbd><kbd>Alt</kbd><kbd>O</kbd> | Open the panel, then type to find something |
| <kbd>⌃</kbd><kbd>⇧</kbd><kbd>V</kbd> | <kbd>Win</kbd><kbd>Alt</kbd><kbd>V</kbd> | Open the clipboard history |

These work while the panel has the keyboard:

| Mac | Windows and Linux | |
| --- | --- | --- |
| <kbd>⌃</kbd><kbd>Tab</kbd> | <kbd>Ctrl</kbd><kbd>Tab</kbd> | The next page, or with <kbd>⇧</kbd> the one before |
| <kbd>⌘</kbd><kbd>1</kbd> to <kbd>9</kbd> | <kbd>Ctrl</kbd><kbd>1</kbd> to <kbd>9</kbd> | The page with this number |
| <kbd>Tab</kbd> | <kbd>Tab</kbd> | The next button, then <kbd>Space</kbd> to press it |
| <kbd>↑</kbd> <kbd>↓</kbd> <kbd>Enter</kbd> | <kbd>↑</kbd> <kbd>↓</kbd> <kbd>Enter</kbd> | Choose something in a list, and use it. A page without a list scrolls, also with <kbd>Page Up</kbd>, <kbd>Page Down</kbd>, <kbd>Home</kbd> and <kbd>End</kbd> |
| <kbd>←</kbd> <kbd>→</kbd> | <kbd>←</kbd> <kbd>→</kbd> | Move a slider or the position in the track, or go along the files on the shelf |
| <kbd>←</kbd> <kbd>→</kbd> <kbd>↑</kbd> <kbd>↓</kbd> | <kbd>←</kbd> <kbd>→</kbd> <kbd>↑</kbd> <kbd>↓</kbd> | Change a colour in its picker, with <kbd>⇧</kbd> by ten steps |
| <kbd>⌃</kbd><kbd>Enter</kbd> | <kbd>Menu</kbd> or <kbd>Shift</kbd><kbd>F10</kbd> | Everything a right-click offers for it |
| <kbd>Space</kbd> | <kbd>Space</kbd> | Show all of what is chosen in the history |
| <kbd>⇧</kbd><kbd>Enter</kbd> | <kbd>Shift</kbd><kbd>Enter</kbd> | Copy from the history without formatting |
| <kbd>⌘</kbd><kbd>P</kbd> | <kbd>Ctrl</kbd><kbd>P</kbd> | Pin what is chosen in the history |
| <kbd>⌘</kbd><kbd>⌫</kbd> | <kbd>Ctrl</kbd><kbd>⌫</kbd> | Delete it from the history, or take a file off the shelf |
| <kbd>⌘</kbd><kbd>Z</kbd> | <kbd>Ctrl</kbd><kbd>Z</kbd> | Bring back what was just deleted from the history |
| <kbd>⌘</kbd><kbd>N</kbd> | <kbd>Ctrl</kbd><kbd>N</kbd> | A new note |
| <kbd>⌘</kbd><kbd>F</kbd> | <kbd>Ctrl</kbd><kbd>F</kbd> | Search the settings |
| <kbd>Esc</kbd> | <kbd>Esc</kbd> | Close a colour picker, clear a search, then close the panel |

The [command line](command-line.md) does the same things from scripts and from other
programs.

## Screen readers

The panel works with VoiceOver on macOS, Narrator on Windows and Orca on Linux. There is
nothing to switch on. Open the panel with its shortcut, which also gives it the keyboard,
and use the keys above. The closed shape is a button called *Oriel*.

- Every tab, button, switch, slider, field and menu has a name, and says how it is set. In
  the settings, it also says what a setting does.
- Whatever can be pressed, set or written in can be used with the keys of the screen reader
  as well. That also goes for sliders and for the position in the track.
- Lists are there as a whole, also what is out of sight.
- What comes by itself is said once nothing else is being said: a timer that is over, a new
  track, what was copied, a low battery, and the first result while you type.

What does not work, or works in another way:

- What a right-click offers is not among the actions that VoiceOver and Narrator list. Go to
  the thing with <kbd>Tab</kbd> or the arrow keys, and open it with
  <kbd>⌃</kbd><kbd>Enter</kbd>, or <kbd>Shift</kbd><kbd>F10</kbd> on Windows. Orca has it as
  the action *menu*.
- Files can only be dragged with a pointer. What lies on the shelf can be opened, shared and
  copied without one.
- Graphs only say their latest value.
- On Linux, a long text is read by the lines it was written in, and not by those on the
  screen.
- While the panel is hidden, screen readers do not find it either.

Without a screen reader, none of this is there, and [it costs next to
nothing](performance.md).

## Where your things are

`oriel path settings`, `oriel path data`, `oriel path notes` and `oriel path cache` print
these places.

| | Settings | Everything else |
| --- | --- | --- |
| macOS | `~/Library/Application Support/Oriel/settings.json` | the same folder |
| Linux | `~/.config/oriel/settings.json` | `~/.local/share/oriel` |
| Windows | `%APPDATA%\Oriel\settings.json` | `%LOCALAPPDATA%\Oriel` |

- To move to another computer, copy these folders while Oriel is not running.
- The settings file has only what you changed. If it has a mistake in it, Oriel starts with
  the defaults and leaves a copy next to it, `settings.json.broken`.
- To begin anew, quit Oriel and delete the folders.
