#!/usr/bin/env python3
"""Cuts the Inter typeface down to crates/oriel-draw/assets/Inter.ttf.

    pip install fonttools brotli
    npm pack inter-ui && tar xzf inter-ui-*.tgz
    scripts/font.py package/variable/InterVariable.woff2 crates/oriel-draw/assets/Inter.ttf

The result has Latin, Greek and Cyrillic letters, punctuation, arrows and keyboard
symbols, in weights from 400 to 700. Oriel takes all other characters from the system.
"""

import sys

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

BLOCKS = [
    (0x0020, 0x007E), (0x00A0, 0x036F),  # Latin, phonetics, accents
    (0x0370, 0x03FF), (0x0400, 0x052F),  # Greek, Cyrillic
    (0x1E00, 0x1EFF),  # more Latin, for Vietnamese
    (0x2000, 0x20BF), (0x2100, 0x218F),  # punctuation, currencies, letterlike
    (0x2190, 0x23FF),  # arrows, maths, keys
    (0x2460, 0x24FF), (0x25A0, 0x27BF),  # circled numbers, shapes, symbols
    (0xFB00, 0xFB06),  # ligatures
]  # fmt: skip
FEATURES = "kern liga calt ccmp locl mark mkmk tnum case frac zero".split()
# Family, style and full names, and the licence.
NAMES = [0, 1, 2, 3, 4, 5, 6, 13, 14, 16, 17, 25]


def main() -> None:
    source, target = sys.argv[1:]

    font = TTFont(source)
    font.flavor = None
    options = subset.Options()
    options.layout_features = FEATURES
    options.name_IDs = NAMES
    options.notdef_outline = True
    options.hinting = False
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=[code for first, last in BLOCKS for code in range(first, last + 1)])
    subsetter.subset(font)
    font.save(target)

    font = instancer.instantiateVariableFont(TTFont(target), {"opsz": 14, "wght": (400, 700)})
    font.save(target)


main()
