# Design

The rules that keep the look and the movement of Oriel in one piece. They come from looking
at every page, every movement and every setting at its limits, again and again, and changing
what was not right. Whoever adds something can hold it against them.

## The look

- **The panel is black, like the notch.** Colour comes from what plays: a soft light behind
  the content, and one accent that is taken from the artwork.
- **The accent is for what moves or is on**, such as the progress of a track, a switch or
  the main button. What is chosen in a list is marked with light, not with colour.
- **Cards hold together what belongs together.** Nothing has a frame that means nothing.
- **Text has three strengths**: what counts, what explains it, and hints. On every theme
  they have a contrast of at least 4.5 and 2.9 to 1 to what is behind them, and the accent
  4.3 to 1. Green, orange and red have 4.5 to 1, also where artwork colours the ground. On
  the accent, text is black or white, whichever has more contrast, which is at least 4.5 to 1
  for any colour. Tests measure that for all twelve themes.
- **Digits that change are equally wide**, so nothing dances.
- **Icons are never the only explanation.** Each has a tip.
- **What goes on fades at its edge**, and its scrollbar shows itself for a second when the
  page opens. Files on the shelf and cards of the stats are cut in the middle there.
- **An empty page says what it is for**, and what to do first.

## The words

- Short and plain. A button says what happens: *Set it back*, *Clear all that is not
  pinned*.
- Names of settings have at most 24 letters. Their explanations are whole sentences.
- Say what is missing, not only that something did not work: *Needs LocalSend or KDE
  Connect*.
- A setting that does nothing right now is dimmed, not hidden, and says why instead of what
  it does.
- What cannot be undone asks for a second click in the same place. There are no dialogs. What
  goes with one click can be brought back for some seconds.

## Room

A page has to work in a panel between 280 and 900 units wide and 80 to 180 high, with text
between 80 and 140%. When there is little room, in this order:

1. words get shorter, such as *14 Feb* instead of *14 February*,
2. names give way to what can be clicked, or stand above it,
3. names of files are cut in the middle, so that their end can still be read.

Nothing may touch, overlap or leave the panel. `cargo xtask limits` draws all of it.

## Movement

- **It explains something**: where a thing came from, where it went, what belongs to it. The
  artwork flies from the closed shape into the page, and the light behind an icon slides to
  the next one.
- **Nothing appears or is gone at once.** The old page leaves while the new one comes. What
  changes together, such as artwork, accent and light, takes the same time.
- **It can be interrupted.** A movement starts from where things are now, with the speed
  they have. The panel hangs on springs. *Smooth* and *Snappy* do not pass their target,
  *Bouncy* does.
- **There are several ways, and they all follow the same rules.** How the panel opens and
  closes only depends on one number, the part of the way that is over
  (`crates/oriel-ui/src/transition.rs`). So each of them can turn back at any time. Nothing
  is cut off where there is no room for it yet: it fades out at the edge.
- **A size is chosen by looking at it.** While somebody changes one, the panel shows what it
  is about, and the setting stays under the pointer.
- **It is short.** Small things take 0.16 seconds, a page 0.3.
- **It keeps pace with the display**, up to 240 frames in a second. A frame takes one to two
  milliseconds to draw on an M4, and less than four at worst.
- **It ends.** Slow things, such as the progress of a track, are drawn again when they have
  moved a quarter of a unit, which nobody can tell from moving all the time.
- **It can be switched off**, here or for the whole system. Then everything is in its place
  at once.

`cargo xtask film` draws every movement as a strip of frames, which shows what is wrong
better than watching it.

## The keyboard

Everything can be reached without a pointer: <kbd>Tab</kbd> goes to every button and row,
lists follow it, and a ring shows where it is. Without a list, the arrow keys scroll. Menus
open at what is chosen, and typing finds an option. Letters go to the page that is open, or
to the launcher.

A screen reader finds the same things in the same order. Every one of them has a name of its
own, which is the word next to it or on it wherever there is one, and what it says without
words, such as with a colour, is said in words there.
