#!/usr/bin/env python3
"""Turns Phosphor icons into crates/oriel-draw/src/icons.rs.

    npm pack @phosphor-icons/core && tar xzf phosphor-icons-core-*.tgz
    scripts/icons.py package | rustfmt --edition 2024 > crates/oriel-draw/src/icons.rs

To add an icon, put its name from https://phosphoricons.com into ICONS.
"""

import json
import re
import sys
from pathlib import Path

ICONS = """
airplane-tilt app-window arrow-clockwise arrow-counter-clockwise arrow-down
arrow-elbow-down-left arrow-right arrow-square-out arrow-up arrows-down-up arrows-left-right arrows-out at backspace barbell
battery-charging battery-empty battery-full battery-high battery-low battery-medium bell
bell-ringing bluetooth book-open bookmark-simple brain briefcase broadcast broom calculator
cake calendar-blank camera camera-rotate caret-down caret-left caret-right caret-up chart-bar chart-donut chart-line
chat-circle check check-circle check-square circles-four clipboard clipboard-text clock cloud-arrow-down code
coffee compass confetti copy copy-simple cpu crop cursor-click desktop device-mobile dots-six-vertical
dots-three download-simple drop drop-half envelope-simple eraser export eye eye-slash fan file
file-text files film-strip flag flame flip-horizontal folder folder-open game-controller gauge gear-six gift globe
graph graphics-card graduation-cap hard-drive hard-drives hash headphones heart heartbeat
hourglass house image info keyboard laptop leaf lightbulb lightning link-simple list-checks
list-dashes lock-simple magnifying-glass map-pin memory microphone minus monitor moon music-note
music-notes note-pencil notepad number-circle-one paint-brush palette paper-plane-tilt
paperclip pause pencil-simple person-simple-run phone picture-in-picture pill play plug plus power
pulse push-pin push-pin-slash question record repeat repeat-once resize rocket-launch rows
scissors screencast selection-background share-network shield-check shopping-cart shuffle
skip-back skip-forward sliders-horizontal smiley snowflake sparkle speaker-high speaker-low
speaker-slash square squares-four stack star stop sun swap tag target terminal-window text-align-left
text-t thermometer-simple timer translate trash tray trophy user video-camera vinyl-record warning
wave-sine waveform webcam webcam-slash wifi-high wind wrench x x-circle youtube-logo spotify-logo apple-podcasts-logo
""".split()

# These consist of lines. Phosphor puts them into a box when they are filled, or
# leaves them thin, so they are drawn with thick lines in both styles.
LINES = """
arrow-clockwise arrow-counter-clockwise arrow-down arrow-elbow-down-left arrow-right
arrow-square-out arrow-up arrows-down-up arrows-left-right arrows-out at bluetooth broadcast check code crop
dots-six-vertical dots-three download-simple graph hash link-simple list-checks list-dashes
magnifying-glass minus paperclip plus power pulse repeat repeat-once resize scissors
selection-background shuffle sliders-horizontal snowflake swap text-align-left text-t translate
wave-sine waveform wind x
""".split()


def explicit(path: str) -> str:
    """Writes out what SVG allows leaving out and the path reader gets wrong.

    That is the letter of a repeated command, and the first control point of a
    smooth curve that does not follow another curve.
    """
    counts = {"M": 2, "L": 2, "H": 1, "V": 1, "C": 6, "S": 4, "Q": 4, "T": 2, "A": 7, "Z": 0}
    result = []
    for command, rest in re.findall(r"([A-Za-z])([^A-Za-z]*)", path):
        numbers = re.findall(r"-?(?:\d+\.?\d*|\.\d+)", rest)
        count = counts[command.upper()]
        if len(numbers) % max(count, 1):
            sys.exit(f"{command} with {len(numbers)} numbers in {path}")
        groups = [numbers[i : i + count] for i in range(0, len(numbers), count or 1)] or [[]]
        for i, group in enumerate(groups):
            # What follows the first pair of a move is a line.
            letter = {"M": "L", "m": "l"}.get(command, command) if i else command
            if letter in "Ss" and result[-1][0] not in "CcSs":
                if letter == "S":
                    sys.exit(f"an absolute smooth curve starts in {path}")
                letter, group = "c", ["0", "0", *group]
            result.append(letter + ",".join(group))
    return "".join(result)


def outline(package: Path, name: str, weight: str) -> str:
    svg = (package / "assets" / weight / f"{name}-{weight}.svg").read_text()
    shapes = re.findall(r"<(\w+)", svg)
    if set(shapes) != {"svg", "path"}:
        sys.exit(f"{name} ({weight}) is not made of paths only: {shapes}")
    return "".join(explicit(path) for path in re.findall(r' d="([^"]+)"', svg))


def main() -> None:
    package = Path(sys.argv[1])
    version = json.loads((package / "package.json").read_text())["version"]
    names = sorted(ICONS)
    if len(set(names)) != len(names):
        sys.exit("an icon is listed twice")
    variants = ["".join(part.capitalize() for part in name.split("-")) for name in names]

    print(f"// Generated by scripts/icons.py from Phosphor Icons {version}. Do not edit.\n")
    print("/// The icons that come with Oriel. The names are those of Phosphor.")
    print("#[allow(missing_docs)]")
    print("#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]")
    print("pub enum Icon {" + "".join(f"{variant}," for variant in variants) + "}\n")
    print("impl Icon {")
    print("/// All icons, sorted by name.")
    print(f"pub const ALL: [Self; {len(names)}] = [")
    print("".join(f"Self::{variant}," for variant in variants) + "];\n}\n")
    print("/// The name of every icon, its filled outline and its line drawing.")
    print(f"pub(crate) static DATA: [[&str; 3]; {len(names)}] = [")
    for name in names:
        lines = outline(package, name, "bold")
        filled = lines if name in LINES else outline(package, name, "fill")
        print(f'[\n"{name}",\n"{filled}",\n"{lines}",\n],')
    print("];")


main()
