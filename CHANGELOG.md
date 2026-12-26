# Changelog

What is new in every version of Oriel. The format is that of [Keep a
Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic
Versioning](https://semver.org/).

## [Unreleased]

## [0.3.1] - 2026-12-26

### Fixed

- On a Mac, a page that you open with a shortcut or a command no longer closes again by itself.
  That happened now and then in 0.3.0, a moment after the pointer had left the panel.

## [0.3.0] - 2026-12-26

Oriel runs hidden now, without an icon anywhere. The panel shows its new size while you change
it, opens and closes in the way that you choose, and keeps the icons of the pages that you pin.
There is a colour picker, a preview and *Undo* for what you copied, and a notice when the
battery is low. Screen readers can read and use all of it. Nearly a hundred faults are gone.

### Changed

- Other keys open the panel and the clipboard history: <kbd>⌃</kbd><kbd>⇧</kbd><kbd>O</kbd>
  and <kbd>⌃</kbd><kbd>⇧</kbd><kbd>V</kbd> on a Mac, <kbd>Win</kbd><kbd>Alt</kbd><kbd>O</kbd>
  and <kbd>Win</kbd><kbd>Alt</kbd><kbd>V</kbd> on Windows and Linux. The old ones took
  *Paste without formatting* from browsers, *Paste* from terminals and *Quick Access* from
  1Password. If you chose keys yourself, they stay.
- The welcome page names the keys for the panel and for the clipboard history, and changes
  them after a click. What it only explains no longer looks like a button.
- Oriel runs hidden. There is no icon in the menu bar or the system tray any more, and there
  never was one in the Dock or the taskbar. *Menu bar icon* in the settings, or *Tray icon*
  on Windows and Linux, brings it back.
- Dates have the order that your system uses: *December 8* in the United States, and *8
  December* in most other places. *Dates*, a new setting, has both.
- Countdowns are in the order in which they matter: what is over comes first, then what ends
  next, and what is paused. Before, one that was over could hide behind newer ones.
- Numbers have the signs that your system uses. In most of Europe, a result is *1.486,31* or
  *1 486,31* now, and it is copied with that comma, too. *Numbers*, another new setting, has
  all of these. You can type them in any way. What could mean two things, such as 1.234,
  means what it does where you live. The stopwatch and the counters do the same.
- Long pages, such as the settings and the history of the clipboard, take up to a third less
  time to draw.
- Everything that moves takes about an eighth less work to draw, and the settings a fifth.
- Artwork is ready in half the time. The frame in which it first shows was the longest one of
  most movements.
- In the launcher, letters from the middle of a word count for less. `ip` does not find the
  clipboard any more, and `word` finds Microsoft Word long before 1Password.
- The launcher comes in more evenly: its icons are no longer all prepared at the same moment.
- With another *Position* or *Island distance*, the panel glides to its new place. Before, it
  jumped.
- Settings that do nothing right now are dimmed, and say why instead of what they do. On the
  screen of a MacBook, those are *Position*, *Closed width* and others for screens without a
  notch. They can still be changed, as another screen makes them useful again. Without
  motion, those are *Motion speed* and the ways to open, close and change pages. *Second
  colour*, *Gradient direction* and *Colour strength* depend on the background.
- The settings of the panel are in groups. What is for screens without a notch is apart from
  what is for the notch of a MacBook.
- Beside a notch, each side of the closed shape is only as wide as what is in it. Before, the
  emptier side was as wide as the full one, and covered menus with plain black. It never
  covers more than a third of the menu bar, nor more than the open panel, and what matters
  least gives way first.
- The page that is open always has its icon at the top. Where not all of them fit, it takes
  the last place before “…”. Icons get a little closer where that makes room for one more.
- Beside a notch, a narrow panel has the row with the icons below it, where they all have
  room. Before, they were gone, and so was the way to the settings. While the panel opens,
  the icons stay where they belong.
- The icons at the top glide to their places when a wider or narrower panel has room for more
  or fewer of them, and the light behind the open page stays with its icon.
- The menu of “…” shows the icons of the pages and the keys that lead to them. *Choose
  pages…* opens the setting for which there are, and in which order.
- A narrow *Closed width* brings what is in the closed shape closer together.
- On the closed shape, the ring of a countdown is beside its time when something else is at the
  left, such as the clock.
- What you add to the closed shape comes and goes gently, such as the next event.
- In the clipboard history, a line sets the broom, which clears everything, apart from the
  icons that only change what is shown.
- In the clipboard history, only one row is lit, and that is the one that <kbd>Enter</kbd>
  and the other keys act on. The pointer moves it, and so do the arrow keys. Before, the row
  under the pointer was lit as well, and nothing said that <kbd>Enter</kbd> takes the first
  one after a search.
- A large picture that you copy takes less memory. The small one in the list is made without
  having all of it at once.

### Added

- Pages can be pinned. They come first and always keep their icon, however little room there
  is. Click on an icon with the right button to pin or hide its page, or choose *Pinned
  pages* in the settings.
- Beside a notch, there is room for few icons. *Page icons* in the settings puts them below
  it, where nearly every panel has room for all of them. By itself, a panel does so when
  fewer than six fit beside the notch.
- Notes show more of Markdown: **bold** and *italic* words, words that are struck, `code`,
  links, quotes, and a line for `---`. Their signs stay there, but faint, and the files stay
  plain text. Quotes go on by themselves when you press <kbd>Enter</kbd>, as lists do, and
  the numbers below a new item go up. *Lists and headings* in the settings is called
  *Show Markdown* now.
- Links in notes open with <kbd>⌘</kbd> or <kbd>Ctrl</kbd> and a click, or from the menu of
  the second button, which can copy them, too.
- While you change a size of the panel, you see what comes of it: the closed shape or the
  open panel, in its real size and place. Only the slider stays where it is. A moment after
  the last change, or with <kbd>Esc</kbd>, the settings are back as they were.
- The eye in the settings of the panel shows the closed shape and then the open panel, each
  for a moment.
- The panel can be much narrower: 280 pt instead of 400, and the closed shape 40 pt instead
  of 80. Everything still has its place there.
- *Announce the charger*, a setting for the notice that shows the charge when it comes or
  goes.
- *Opening* and *Closing*, two settings for the way the panel comes and goes. It grows out of
  its closed shape as before, or it slides down from the edge of the screen, zooms, unfolds
  or fades, and it goes back in any of these ways.
- *Changing pages*, a setting for the way one page makes room for another. They slide as
  before, push each other away, zoom or fade.
- As soon as you choose how the panel moves, it shows you: it closes and opens in that way,
  or changes the page, and then the settings are back where they were.
- A notice when the battery is low: at 20% and once more at 10%, with the time that is left.
  It also comes through while an app is in full screen. *Low battery* and *Very low battery*
  in the settings of the panel change the levels or switch them off.
- *Announce the volume*, a notice with a bar when it is louder or quieter, and with the name
  of the device when the sound moves to another one. It is off until you want it.
- *Where I work*, a choice for *Screen* in the settings of the panel. The closed shape goes
  along to the screen with the window that you use, and a shortcut opens the panel there, or
  where the pointer went since.
- What a right-click offers opens with the keyboard as well: with
  <kbd>⌃</kbd><kbd>Enter</kbd> on a Mac, and with <kbd>Menu</kbd> or
  <kbd>Shift</kbd><kbd>F10</kbd> elsewhere. It is for what <kbd>Tab</kbd> or the arrow keys
  went to.
- VoiceOver, Narrator and Orca read everything on the panel and use it: every button,
  switch, slider and field has a name, and news such as a timer that is over are said. [The
  guide](docs/guide.md#screen-readers) says what works. It costs people who use none next
  to nothing.
- The space bar picks an option from an open menu, as <kbd>Enter</kbd> does.
- <kbd>⌘</kbd><kbd>1</kbd> to <kbd>9</kbd> and <kbd>Ctrl</kbd><kbd>Tab</kbd> lead to other
  pages from an open menu as well.
- *Quit*, below the general settings. Before, only the menu of the icon had it.
- A colour picker. Click on a colour in the settings, and pull on the area and the bar below
  it, or take one of the colours to begin with: those of the themes, of your other settings
  and of what is playing. The whole panel follows at once. The arrow keys do the same.
- Colours can be written like `#ff9f0a`, `fa0`, `rgb(255, 159, 10)` or `orange`, in the
  settings and with `oriel set`.
- The arrow keys go along the files on the shelf, and <kbd>⌘</kbd><kbd>⌫</kbd>, or
  <kbd>Ctrl</kbd><kbd>⌫</kbd>, takes one off. Pages without a list, such as the stats and the
  settings, scroll with the arrow keys, <kbd>Page Up</kbd>, <kbd>Page Down</kbd>,
  <kbd>Home</kbd> and <kbd>End</kbd>.
- The search field of the settings shows the keys that lead there.
- The launcher finds the settings of Oriel by their names, and its themes: `closed width`
  leads to that setting, and `theme snow` changes how the panel looks. `hide` and `quit` do
  what they say.
- The launcher opens addresses such as `192.168.1.1` in the browser.
- An email address in the launcher begins a mail.
- The launcher takes angles in degrees, as in `sin(90°)`. For `sin(90)`, which can mean two
  things, it has a result in radians and one in degrees, and says which is which.
- Very large and very small results are short, such as `1e20`, and the launcher can read them
  as well.
- `20% off 80` in the launcher is 64.
- The launcher knows numbers such as `0x1f`, and writes others like that: `255 in hex`,
  `binary` or `octal`.
- *Undo* in the clipboard history. For eight seconds, it brings back what you deleted there,
  one entry or all of them, and so does <kbd>⌘</kbd><kbd>Z</kbd> or
  <kbd>Ctrl</kbd><kbd>Z</kbd>. After that, or when Oriel quits, it is gone from the disk,
  too. What an app marked as a secret is gone at once.
- The launcher understands `5 ft 11`, `1 h 30 in min` and `1 m 80 in ft`. Heights in feet and
  inches turn into centimetres.
- A preview in the clipboard history. <kbd>Space</kbd> shows all of an entry: a text with its
  lines, a picture, a colour or the files, with the size, the app and the time. The arrow keys
  go on to the next one.
- An entry in the clipboard history that does not fit into its row shows more of itself when
  the pointer rests on it.
- Countdowns can end at a time of the day: `lunch at 12:30`, `until 3pm` or `tomorrow at 9`.
  They also understand `half an hour`, `2 days`, `1½ h` and the units of other languages,
  such as `5 Minuten`.
- While you type a countdown, the field says how long it takes and until when. The launcher
  does so too, and `oriel timer` when it has started one.
- Counters can have parts, as in `Water 1.5 l by 0.25`. The field says what a text comes to
  while you type, and what is wrong with `31 Feb`.
- Counters understand `Trip 2/14/2027`, in the order that your system has, `Trip tomorrow`
  and `Trip next Friday`.
- *Updates*, below the general settings, asks GitHub whether there is a newer Oriel. *Daily
  update check* does so once a day, and is off at first. A new version puts a dot on the
  gear, and the settings then have the command that updates Oriel. Nothing about you is
  sent, and nothing is downloaded.
- On a Mac, installing Oriel with one command also makes `oriel` a command for the terminal,
  without an administrator, and says where it is. Another program of that name stays.

### Fixed

- On a Mac, what plays in Safari comes from Safari. Before, it came from a hidden part of it
  with a name of its own, so that *Ignored apps* did not leave it out, and a click on the
  artwork did not lead there.
- The time and the battery at the top of the panel fade in and out when its width changes.
  Before, they popped up and were gone at once.
- When you drop a file on a full shelf, the shelf scrolls to it. Before, it came in at the end,
  where nobody saw it.
- Oriel does not quit any more when a screen is unplugged while the menu for *Screen* is open
  and you pick one.
- The buttons that jump forward and back work in players that do not know how long something
  is. Before, they could lead back to the start.
- A small file that unpacks to a gigantic picture is not opened any more. It could take
  gigabytes of memory.
- On a Mac with a Greek, Russian or Arabic keyboard, among others, shortcuts in the panel such
  as <kbd>⌘</kbd><kbd>V</kbd> and <kbd>⌘</kbd><kbd>Z</kbd> work. Before, nothing happened.
- On a Mac, the clipboard history stays until the computer restarts, as it should. Before, it
  could be gone after an update of Oriel when macOS had corrected the clock meanwhile.
- On a Mac, Oriel also rests when the screen lights up and is still locked, and while
  somebody else uses the computer. On Linux, it does the latter, too.
- While the screen is dark or locked, nothing moves on the panel any more, and Oriel needs no
  power for that. Before, the bars of the player went on in the dark.
- On a Mac, the panel closes even if the system does not say that the pointer has left it.
  Before, it could stay open, in rare cases, until the pointer came back.
- The slider for the limit of the clipboard history had *No limit* next to the smallest
  number, so that one touch could throw nearly everything away. It is at the other end now,
  and older copies or files on the shelf only go once you leave the settings.
- What made room for new copies left its pictures on the disk until the next start.
- A note that you change on another device, or in another program, is never written over any
  more. Oriel goes on from what the file says now. If both have changed, the other text
  becomes a note of its own.
- An accent colour that you choose is used from then on: *Accent* turns to *Own colour* by
  itself. Before, nothing changed while music was playing.
- The speed of the network and the disks, and the total traffic, count as Finder and other
  file managers do. Before, a file of 1 GB was only 0.93 GB of traffic.
- Very long notes open, scroll and take what you type almost as quickly as short ones, and
  need a fraction of the memory. Before, every letter had all of the text laid out again.
- What has no room yet while the panel opens, and none any more while it closes, fades out
  at the lower edge. Before, it was cut off there.
- While a page makes room for another one, it keeps its size, and nothing jumps when you go
  back to it before it is gone.
- On a narrow panel, there is one of the two at a time: the note, or the list of all notes.
  *Notes*, above the note, leads to the list. Before, they were beside each other, and the
  note had room for a word or two.
- The ring that shows where the keyboard is goes along when
  <kbd>Ctrl</kbd><kbd>Tab</kbd> turns the page. Before, it stayed on the icon of the last
  one. It is not lost any more for somebody who presses <kbd>Tab</kbd> while the panel is
  still opening.
- The arrow keys go from one note in the list to the next, once <kbd>Tab</kbd> has gone to
  one. The two lines of a note there do not touch any more when the text is large.
- On a narrow panel, what changes a setting is below its name where there is not enough room
  beside it, and there are four lines to explain it. Before, names and explanations were cut
  off. So were the numbers beside the sliders when the text is large.
- On a narrow panel, the two texts of a translation are one below the other. Before, the
  names of the languages ran into the button between them.
- The words *fastest* and *slowest* stand beside these laps. Before, only green and red told
  them apart, which many people cannot see.
- `4 min 30` is a countdown of four and a half minutes. Before, it took only four, and was
  called *30*. `1 day` took a minute, `meeting at 15:00` ended after 15 of them, and `set
  timer 5 minutes` was called *set timer*.
- The launcher does not take `1 h in min` for a countdown any more.
- `Steps 10 000`, `Steps 10,000` and `Steps 10k` all have a goal of 10,000. Before, the
  first had one of 10, and the others none. `8 glasses of water` counts glasses of *water*.
- The pages for timers and counters fit into a small panel, and one with large text. Before,
  the field was pushed out of it, buttons lay on top of each other, words were cut to
  *Countdo…*, and in a low panel the second row of times was cut off.
- The fields for a new countdown and a new counter say what they are for on a narrow panel
  as well. Before, there was only `+…`.
- Three and more countdowns fill a wide panel. Before, a part of it stayed empty.
- Opening Oriel once more on a Mac opens the panel, as it does elsewhere. Before, nothing
  happened.
- The panel opens when the pointer rests on it, and no longer when it only passes. Before,
  moving along the menu bar opened it nearly every time. Going up to it is as quick as ever.
- The panel stays open when it gets smaller while the pointer rests further down, such as
  when a shorter page follows. Before, it closed although nobody had moved.
- Opening Oriel once more on a Mac does not take the keyboard away from the app you were in.
  Before, what you typed afterwards went nowhere until you clicked on a window.
- The panel stays closed after <kbd>Esc</kbd> when the pointer rests on it. Before, it opened
  again at once on a Mac, and on Linux with X11.
- The dot for a timer that is over is also on “…” while *Timers* is in there, and beside its
  name in the menu.
- The slider for the width of the panel stays under the pointer. Before, it ran away from
  it, and the panel trembled.
- With a light theme on a MacBook with a notch, the clock, timers, titles and notices beside
  the notch can be read. Before, they were black on black.
- With the theme Snow on a MacBook with a notch, the panel goes evenly from black to its
  light colour as it opens, and back. Before, it jumped between black and grey.
- The panel goes on while Oriel writes your settings, timers, counters, notes and what you
  copied. Before, it could stand still for a second while you pulled a slider, when the disk
  was slow or a virus scanner looked at the file. It is also gone at once when you quit.
- What you delete from the clipboard is erased from the disk before anything else is written
  there, and Oriel only ends once it is. It gives up on a disk that has not answered for five
  seconds.
- The clipboard no longer reads pictures from the disk while it is drawn, so that it opens
  and scrolls smoothly on slow disks as well.
- The panel also goes on while you put files on the shelf that are on a slow network drive.
- The settings keep their order while the panel opens on them. Before, everything moved to
  another place on the way.
- On MacBooks with a notch, the panel stays away while an app is in full screen, as the
  setting says. Before, it came back after a moment. On every Mac, it now also hides when
  two apps share the screen, and for players such as mpv that fill it in their own way.
- On MacBooks, the stats page only says how long the battery lasts once macOS knows. Before,
  it was 1092 hours for some minutes after the charger came or went.
- A battery that is plugged in and stops at 80% to last for more years is not called full or
  charged any more, but plugged in.
- Oriel says at once that the charger came or went. Before, that could take half a minute.
- Laptops with two batteries show both as one. Before, only the first one counted.
- On macOS, a window that is only as large as the screen does not hide the panel any more.
  It did when it went on behind the menu bar, or with the menu bar and the Dock out of
  sight.
- On macOS, the panel moves along when displays are arranged in another way. Before, it
  stayed where its display had been, which could be nowhere.
- The panel goes to another display as soon as you choose it in the settings. Before, that
  took another start of Oriel.
- The panel comes back when its display is unplugged while an app fills it. Before, it
  stayed away for good.
- When you switch the player on again, it shows what plays. Before, that took another start
  of Oriel, too.
- An app that you put on the list of those to ignore is gone at once. Before, it stayed
  until its next track.
- On Sway, the panel stays away from windows that start in full screen, and from those you
  come back to.
- On Linux, the panel stays away from a film while you work on another screen.
- The last notice does not shine through any more while the panel closes.
- Over an app in full screen, the panel closes the way it does elsewhere. Before, it was gone
  at once.
- While the panel closes, it keeps the page that was open. Before, it went to another one
  first if a shortcut or a command had opened it, and what you had looked for was gone.
- What you typed on one page does not hold the panel open any more once the keyboard has
  taken you to another page.
- The space bar and <kbd>Enter</kbd> go to the field that you type in. After <kbd>Tab</kbd>,
  they pressed another button, or did nothing. <kbd>Tab</kbd> now goes on from that field.
- With an input method, such as those for Chinese and Japanese, the first letters on the
  notes page belong to the note. Before, they started the launcher.
- What you type on the clipboard page and in the settings searches there, also after a click
  on something else. Before, it could start the launcher. The launcher itself takes letters
  after <kbd>Tab</kbd> now.
- The search of the settings is empty when the panel opens again, as in the clipboard.
  Before, the old words stayed, and the new ones were added to them. What you type after you
  come back from another page is a new search too.
- <kbd>Tab</kbd> also reaches the artwork, the position in the track, which the arrow keys
  then move, the button that swaps languages, the boxes in a note, events with a link, and
  the settings where you choose several things. It goes through the icons at the top from
  left to right.
- In the clipboard history and the launcher, <kbd>Enter</kbd> takes what <kbd>Tab</kbd> went
  to. Before, it could be another entry, the one that the arrow keys were at. On the shelf,
  it opens the file, and did nothing before.
- What is written on the accent colour, such as *Begin* on the welcome page, is black or white,
  whichever is easier to read on it. White was used on too many light colours.
- Red, orange and green are dark enough to read on light themes, and light enough where the
  artwork colours the panel. The second click that deletes something is on solid red.
- Colours in the settings can be typed letter by letter. Before, every letter that you took
  away or added was undone at once, and only pasting a whole code worked.
- A comma, and a space between two words, can be typed in the settings. Before, both were
  gone right away, and there was no way to add a second name to *Ignored apps* or
  *Bookmarks*.
- What goes on below or beside its edge shows that. It fades there, the scrollbar can be
  seen for a second when a page opens, and files on the shelf and rows of the stats are cut
  in the middle. Before, a page could end between two rows, as the sections of the settings
  did.
- The speed of disks has the same arrows as that of the network, instead of *R* and *W*.
- The names of files on the shelf are cut in the middle when they almost fit on one line,
  and their size stays below. Before, the ending could be alone on the second line.
- On the home page, the time of an event that is on or begins soon has the accent colour.
- When the camera is not allowed, the mirror says in which settings you can change that.
- With large text in a narrow panel, the stats leave out graphs that would only be a blot.
- Names of files such as `main.rs` and `photo.png` start a search in the launcher. Before,
  <kbd>Enter</kbd> led to a website that is not there.
- `10 % 3` in the launcher is 1, the rest of that division. Before, it was 0.3.
- On a narrow panel, the clipboard page has room for the search and for what was copied. The
  icons that filter are in a menu there, and only the time is said, not the app.
- In the clipboard history, you can go on to type after a click that pins, deletes, brings
  back or filters. Before, the search had lost the keyboard.
- On Windows, files in the clipboard history have their names. Before, there was all of the
  path, and often only its beginning could be read.
- When pages or things on the closed shape are put in another order in the settings, no piece
  of them stays behind on the setting below.
- The words on the welcome page fit where the panel is low, narrow or has large text. They
  ran over the buttons before.
- On a narrow panel, the calendar has the events below the month, where there is room to
  read them. On a low one, the points below a day keep away from the days in the next row.
- Where there is little room, the launcher writes a name in full before anything beside it,
  and long results get smaller instead of losing their last digits.
- What the calendar and the mirror say while they are empty is not cut or covered by a button
  any more, however small the panel is and however large the text.
- On a Mac, Oriel does everything that it does otherwise when it was started through a
  link, such as one in `/usr/local/bin`. Before, that one never knew what plays, and could
  neither translate nor ask for your calendar or the camera.
- On Linux, *Open at login* starts the right program when you switch it on after an update
  and before another start of Oriel.
- The pages about building Oriel name the Rust that it takes, which is 1.95. An older one
  was said to be enough, and was not.
- When the panel closes, Oriel gives back the memory that only the open one needs. Before,
  it kept the large picture of the panel, and every icon and small picture that you had
  scrolled past.
- `oriel set` refuses a number that a setting cannot have, and says from where to where it
  goes. Before, it stored the nearest one without a word.
- `oriel get mirror.zoom` says 1.3 when that is what you set. Before, it was
  1.2999999523162842.

## [0.2.2] - 2026-12-25

### Changed

- Dates and times are worked out by [jiff](https://github.com/BurntSushi/jiff), since the
  authors of chrono have given it up. How far clocks are ahead of UTC comes from the system.
- On macOS, what you copied last is in the clipboard history as soon as you open it. Before,
  that could take a second.
- On macOS, copies that a program makes by itself are not kept, and neither are those with
  the marks that 1Password, KeeWeb, TextExpander, TypeIt4Me and Typinator have of their own.
- Apple has announced that macOS will ask before programs read what others copied. When it
  does, Oriel reads every copy once, so that there is one question and not several.
- On macOS, documents on the shelf look like pages, as in the Finder. Before, they were
  white squares, which had no edge with light themes.
- Pictures in the clipboard history and on the shelf have an edge that is hardly to be seen,
  so that a white screenshot can be told from a white panel.

### Fixed

- Counters read years with two digits as they are meant. `Trip 14.2.27` waited for the year
  27, which is long over.
- The numbers of weeks are the same as in other calendars where weeks begin on Sunday or
  Saturday. In 2026, they were one too low.
- On macOS, the clipboard history no longer misses a copy that takes a program a moment, as
  a large picture can. A password that is only marked as one a moment later is skipped, too.
- On macOS, the time is right as soon as you are in another time zone. That could take half
  a minute.
- On Windows and Linux, the keys on the welcome page fit in their place, and the settings
  say tray icon instead of menu bar icon.
- The mark for keys that something else has no longer covers long combinations.
- After an update from version 0.1.0 or 0.2.0, the settings file only has what you changed
  right away. Before, that took the first change.
- The command that installs Oriel tries again when a download fails.

## [0.2.1] - 2026-12-25

### Changed

- The settings file only has what you changed. When a new version comes with better
  defaults, they reach you, too.

### Fixed

- The mirror is there after an update from version 0.1.0.
- On macOS, your events are back as soon as you allow the calendar again after an update.
  Before, that took another start of Oriel.
- The panel stays open while macOS asks whether Oriel may see your calendar.
- With motion turned off, pages are up to date every time the panel opens.

## [0.2.0] - 2026-12-25

### Added

- **Mirror.** See how you look before a call. The camera turns on when you click, and off
  when you turn to another page or the panel closes. The picture can be wide, a photo or
  round, come closer, and be swapped or not. `oriel show mirror` and a shortcut open it.

### Changed

- The panel closes when it opens the settings of the system, since it was in front of them.

### Fixed

- Copying a large picture no longer stops everything that moves for a moment. On macOS,
  starting an app no longer does either.
- Memory that a large picture needed goes back to the system. On macOS, up to 200 MB stayed
  in use after one was copied.
- Artwork always belongs to what plays. A large picture could arrive late and replace that
  of the next track, and on Linux nothing else was heard while one was loading.
- On Windows, covers from Spotify come without its border and logo. On Linux, those of older
  versions of Spotify are found.
- Players on the list of ignored ones no longer give the panel their colours.
- The app for macOS can be built with tools older than Xcode 26, without translations.

## [0.1.0] - 2026-12-25

The first release, for macOS 14 and newer, Windows 10 and 11, and Linux desktops with
Wayland or X11.

### Added

- **The panel.** A notch at the top of the screen that opens when you point at it, or an
  island. It finds the notch of a Mac, moves in step with displays of any rate, and hides
  behind applications that fill the screen.
- **Now playing.** Title, artist, artwork and position from any player that the system
  knows, with buttons, a bar to drag and moving bars beside the artwork. Colours follow the
  artwork.
- **Clipboard history.** Text with its formatting, links, colours, code, pictures and files,
  without a limit until the computer restarts. Search, filters, pins, and secrets of
  password managers left out.
- **Shelf.** Files dropped on the notch, to be dragged out again or sent with AirDrop, the
  sharing window of Windows, or LocalSend, KDE Connect and Bluetooth on Linux.
- **Stats.** Processor, memory, disks, network, graphics, battery, power, temperature, load,
  uptime and the busiest apps, as bars, rings, graphs and numbers, also on the closed notch.
- **Launcher.** Applications, calculations, units, countdowns, bookmarks and web searches.
- **Calendar.** A month with the events of the Mac or of calendar links, reminders, and a
  button to join calls.
- **Notes** in Markdown files, **timers** with rounds of work and breaks, **counters** with
  goals for every day, and **translations** on the Mac or with a server of your choice.
- **Settings.** More than 150, with twelve themes, a search, and shortcuts for everything.
- **Commands**, such as `oriel toggle` and `oriel timer tea 4 min`, for scripts and for the
  shortcuts of a desktop.

[Unreleased]: https://github.com/Leeevai/oriel/compare/v0.3.1...HEAD
[0.3.1]: https://github.com/Leeevai/oriel/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/Leeevai/oriel/compare/v0.2.2...v0.3.0
[0.2.2]: https://github.com/Leeevai/oriel/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/Leeevai/oriel/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/Leeevai/oriel/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/Leeevai/oriel/releases/tag/v0.1.0
