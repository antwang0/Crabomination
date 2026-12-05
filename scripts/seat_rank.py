#!/usr/bin/env python3
"""Seated cards ranked by pod-deck count — the order the rulings passes walk.

Counts each factory ident across `pod/decks.rs` `&[CardFactory]` arrays, basics
dropped, ties alphabetical.

    python3 scripts/seat_rank.py LO HI      # print "rank count ident" for LO..=HI
"""
import collections
import re
import sys

BASICS = {
    "plains", "island", "swamp", "mountain", "forest", "wastes",
    "snow_covered_plains", "snow_covered_island", "snow_covered_swamp",
    "snow_covered_mountain", "snow_covered_forest",
}


def main() -> None:
    lo, hi = int(sys.argv[1]), int(sys.argv[2])
    src = open("crabomination/src/pod/decks.rs").read()
    cnt = collections.Counter()
    for m in re.finditer(r"&\[CardFactory\]\s*=\s*&\[(.*?)\];", src, re.S):
        body = re.sub(r"//[^\n]*", "", m.group(1))
        cnt.update(re.findall(r"[a-z_][a-z0-9_]*", body))
    rows = sorted(((c, i) for i, c in cnt.items() if i not in BASICS), key=lambda r: (-r[0], r[1]))
    print(f"{len(rows)} ranked", file=sys.stderr)
    for k, (c, i) in enumerate(rows, 1):
        if lo <= k <= hi:
            print(k, c, i)


if __name__ == "__main__":
    main()
