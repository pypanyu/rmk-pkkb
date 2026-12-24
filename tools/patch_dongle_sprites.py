#!/usr/bin/env python3
"""Rewrite the PIKACHU / GUNDAM sprite tables inside src/bongocat.rs.

`src/bongocat.rs` is a ~48 KB generated display module, too large to push
through the GitHub contents API from a script. The two head sprites are the
only part of it that changes when the artwork is redrawn, so the artwork lives
here as plain ASCII and this script patches it in place:

    python3 tools/patch_dongle_sprites.py     # edit src/bongocat.rs in place

CI runs it right after checkout, so a build always compiles the artwork in this
file even when the rest of the module is older. The output is stable and the
script is idempotent: running it twice changes nothing.
"""

from __future__ import annotations

import pathlib
import re
import sys

# 32x27 Pikachu head traced from the reference art ('#' = lit pixel).
PIKA = """
###..........................###
#.###......................###.#
#...##....................##...#
#...###..................###...#
##..####................####..#.
.#..#####..............#####..#.
.#.######.............######.##.
..########............########..
...##########################...
....########################....
.....######################.....
.......#################........
.......##################.......
.......##################.......
......###################.......
......####...########...##......
......####...########...##......
......####...########...##......
........#################.......
........########.########.......
......####################......
......#########..#########......
......########.##.########......
.......##################.......
........################........
.........##############.........
...........#########............
"""

# 24x29 RX-78-2 head: V-fin blades, helmet, slanted eye sockets, breather.
GUNDAM = """
...#.................#..
..###...............###.
.####...............####
######.............#####
.######...........######
..######.........######.
...######.......######..
....#####.......#####...
....#################...
.....###############....
.....###############....
.....###############....
....#################...
....#################...
....#################...
....###....###....###...
....##.#..#####..#.##...
..####....#####....####.
..##########.##########.
..##########.##########.
..##########.##########.
..##########.##########.
..##########.##########.
..##########.##########.
..#####################.
....#####.......#####...
....#####..###..#####...
.....####.......####....
.....###############....
"""

SPRITES = (("PIKA", PIKA), ("GUNDAM", GUNDAM))


def rows(art: str) -> list[str]:
    return [line.strip() for line in art.strip().splitlines() if line.strip()]


def table(name: str, art: str) -> str:
    body = "".join('    "%s",\n' % row for row in rows(art))
    return "const %s: [&str; %d] = [\n%s];" % (name, len(rows(art)), body)


def main() -> int:
    root = pathlib.Path(__file__).resolve().parent.parent
    path = root / "src" / "bongocat.rs"
    source = path.read_text(encoding="utf-8")
    original = source

    for name, art in SPRITES:
        shape = rows(art)
        widths = {len(r) for r in shape}
        if len(widths) != 1:
            return fail("%s rows are ragged: %s" % (name, sorted(widths)))

        pattern = re.compile(r"const %s: \[&str; \d+\] = \[.*?\n\];" % name, re.S)
        if not pattern.search(source):
            return fail("sprite table %s not found in %s" % (name, path))
        source = pattern.sub(table(name, art), source, count=1)
        print("patched %s (%dx%d)" % (name, len(shape[0]), len(shape)))

    if source != original:
        path.write_text(source, encoding="utf-8")
        print("wrote %s" % path)
    else:
        print("already up to date")
    return 0


def fail(message: str) -> int:
    print("error: " + message, file=sys.stderr)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
