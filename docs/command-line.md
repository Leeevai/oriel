# The command line

`oriel` starts Oriel, or opens its panel if it runs already. With a command, it talks to the
Oriel that runs, so scripts, other programs and the shortcuts of your desktop can use it.

| Command | What it does |
| --- | --- |
| `oriel toggle` | Open the panel, or close it |
| `oriel show [PAGE]` | Open the panel, on a page such as `clipboard`, `stats` or `settings` |
| `oriel hide` | Take Oriel off the screen, or bring it back |
| `oriel quit` | End Oriel |
| `oriel play`, `pause`, `play-pause` | Go on with what plays, or stop it |
| `oriel next`, `previous` | Go to another track |
| `oriel add FILE...` | Put files on the shelf |
| `oriel timer TEXT` | Start a countdown, such as `oriel timer tea 4 min`, and say when it ends |
| `oriel translate [TEXT]` | Translate a text, or what was copied last |
| `oriel get [KEY]` | Say what a [setting](settings.md) is, or what all of them are |
| `oriel set KEY VALUE` | Change a setting |
| `oriel reset KEY` | Give a setting its default |
| `oriel theme NAME` | Put on a theme |
| `oriel path [NAME]` | Say where the settings, data, cache or notes are |
| `oriel help`, `version` | Say this, or which version it is |

`get`, `set`, `reset`, `theme` and `path` also work while Oriel does not run.

What cannot be done changes nothing. The command then says why on the error output, such as
`panel.open_delay is a whole number from 0 to 1500`, and ends with 1 instead of 0.

## Where it is

- **macOS:** the installer makes the command and says where it is: in a folder that your
  shell knows already, such as the one of Homebrew, or else in `~/.local/bin`. It never
  needs an administrator, and another program of that name stays. If you have dragged Oriel
  into *Applications* yourself, make a link once:

  ```bash
  mkdir -p ~/.local/bin
  ln -s /Applications/Oriel.app/Contents/MacOS/oriel ~/.local/bin/oriel
  ```

  The shell of a new Mac does not look into that folder. After this, every new terminal
  does:

  ```bash
  echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zprofile
  ```

- **Linux:** `/usr/bin/oriel` from the package, `~/.local/bin/oriel` from the archive.
- **Windows:** in the folder `bin` next to `oriel.exe`. Add that folder to your *Path* once,
  which *Edit environment variables for your account* in the Start menu does.

## Examples

Put the newest screenshot on the shelf:

```bash
oriel add "$(ls -t ~/Desktop/*.png | head -1)"
```

Another look in the evening:

```bash
oriel theme Midnight
oriel set appearance.accent "#ff9f0a"
oriel set appearance.accent_from custom
```

Say when something long is done:

```bash
make && oriel timer "Done 1 s"
```

## When something goes wrong

`oriel --trace` starts Oriel and has it say what it hears and does. These lines help in a
bug report. They contain the titles of what plays, but not what you copy.
