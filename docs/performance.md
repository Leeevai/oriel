# Performance

Oriel runs all day, so being cheap is a hard requirement. This page says what it costs, how
that was measured, and what keeps it low.

## What it costs

| | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Closed, nothing plays | 0.03% | 0.00% | 0.00% |
| Closed, music plays | 0.6 to 0.8% | 0.3% | 0.1 to 0.2% |
| The home page, music plays | 0.9 to 1.4% | 0.3 to 0.4% | 0.2 to 0.5% |
| The stats page, music plays | 2.1 to 3.3% | 1.0 to 1.1% | 0.8 to 2.4% |
| Memory after the start | 7 to 8 MB | 2 MB | 9 to 10 MB |
| Memory with the home page open | 11 to 14 MB | 10 MB | 14 to 16 MB |
| Memory after much use, closed | 12 to 13 MB | 6 to 10 MB | 18 to 19 MB |

The mirror needs more, since every picture of the camera is a new one: between 1 and 17%
while it is on, and nothing once it is off. Cameras that send JPEG pictures need the most.

The shares are of one processor core, over 10 to 30 seconds. A computer with ten cores has a
thousand percent. Memory is what the *Activity Monitor* and the *Task Manager* show, and on
Linux the proportional share (`Pss`), which also counts what is only read from files.

Except for the mirror, these are from version 0.3.0 with its default settings, in virtual
machines of GitHub: macOS 15 and 26, Windows Server 2025, and Ubuntu with X11. The higher
numbers for Linux are from a screen with twice the usual sharpness. In the same machines,
version 0.2.2 needed as much processor time, and 1 to 2 MB more memory on macOS. Whenever
something moves, the system also has a little work to bring it to the display, which is not
in these numbers.

### On a MacBook with a notch

A display with twice the usual sharpness has four times the pixels, and so has every picture
that Oriel keeps for it. Somebody measured version 0.2.2 on a MacBook Pro with a notch, whose
display has 1512 × 982 points at twice the sharpness. This is what `footprint` said in one
short session:

| | Memory |
| --- | --- |
| Just started, closed | 14 MB |
| The first start, with the welcome page | 24 MB |
| The home page, after a little use | 34 MB |
| Closed again after some pages | 28 MB |

While it was closed, it used no processor time that could be measured in ten seconds.

Version 0.3.0 keeps less once the panel has closed. After the same pages, copied pictures
and icons of apps, that was 14 MB instead of 16 in a virtual machine with macOS 26 and a
display of the usual sharpness. Nobody has measured it on a MacBook yet.

### The helper called `perl`

On a Mac, the *Activity Monitor* also lists `perl`. That is the helper that reads what
plays, inside [a program of macOS that may](architecture.md#now-playing-on-macos). It takes
about 4 MB more, which are not in the numbers above, and ends when Oriel does.

## How long a frame takes

The time to paint one frame, on an Apple M4 at twice the usual sharpness, 660 points wide:

| Movement | On average | The slowest |
| --- | --- | --- |
| The panel opens | 1.4 ms | 2.9 ms |
| It closes | 0.4 ms | 2.8 ms |
| Turning to another page | 1.3 to 2.3 ms | 3.7 ms |
| Scrolling the clipboard history | 1.2 ms | 1.4 ms |
| Another track, with new artwork | 1.1 ms | 2.2 ms |
| Another track while it is closed | below 0.1 ms | 0.7 ms |
| The progress of a track, on the home page | below 0.1 ms, three times a second | 0.1 ms |

A display with 120 frames in a second needs a new one every 8.3 ms, one with 60 every 16.7
ms. Every movement was also played in a window on a display with 60: all frames came in
time, none was missed.

## What keeps it low

**Nothing runs without a reason.** There is no loop that draws all the time. Whatever moves
or counts asks for its next frame, and the program sleeps until then. With nothing playing
and the panel closed, it wakes up only to ask macOS whether something was copied, since
nobody says so there.

**Only what is different is drawn.** A page is not painted again when a second passes, only
the digits are. The rest of the pixels stay as they are, on the way to the display too.

**Slow things move in steps that nobody can see.** The progress of a track is painted when
it has moved a quarter of a unit. That is about three times a second, not 60.

**What is not seen is not measured.** Measurements, the busiest apps and temperatures are
read while something shows them. When the panel closes, the thread that reads them lets its
instruments go.

**The system says what happens.** Tracks, positions, files, the charger, the calendar, sleep
and the lock arrive as notifications, and nothing asks for them in between. Where a player
only says its position when it changes, Oriel goes on counting by itself.

**Screen readers cost others next to nothing.** What is on the panel is only written down for
them [once one asks](architecture.md#screen-readers). Without one, the processor time, the
time for a frame, and on macOS and Windows the memory after the start are the same as they
were before Oriel could do this. On Linux it is 0.3 MB more, nearly all of it parts of the
file that the system can let go of. The file itself is larger by 0.3 to 0.4 MB.

**It rests with you.** While the display is dark, the computer sleeps or is locked, it does
nothing at all.

**Memory is given back.** The closed shape needs a small picture, so the large one goes when
the panel closes. So do the icons and small pictures that came into sight by scrolling. What
is seen first stays, and the panel opens again as quickly. A long clipboard history keeps
its pictures on the disk, not in memory. An allocator likes to keep large blocks for whoever
needs one next, which can be 200 MB after somebody copied a picture. So those come straight
from the system, and go back to it at once. On Windows, the system keeps a copied bitmap in
every program that read it, until something else is copied.

## Your part

These settings cost more or less, in this order:

1. *Visualizer speed*, for the moving bars while music plays. They move 12 times a second by
   default. With *None* as the *Visualizer*, music costs next to nothing.
2. Measurements on the closed shape, and *Interval when closed* for how often they are read.
3. *Interval* for the pages, while they are open.
4. *Motion*.

## Measure it yourself

```bash
cargo run --release -p xtask -- frames
cargo run --release -p xtask -- pacing
```

The first draws every movement as fast as it can and says how long its frames take. The
second plays them in a window and says how evenly they come. For the program itself, look at
it in the *Activity Monitor* or the *Task Manager*, or with `top`.
