#!/usr/bin/env python3
"""Printed "whenever ... PLAYS a land" vs `EventKind::LandPlayed`, which hears
every land that enters (landfall's event).

A land an effect puts onto the battlefield isn't played (CR 305.4), so the
trigger needs `shortcut::land_was_played()` or a test of `TriggerEventAmount`
(2 = from somewhere other than a hand). A row is a card whose oracle has such a
trigger, never says a land "enters", and whose definition hears `LandPlayed`
without reading the amount (Burgeoning, The Endstone). `--gate` exits 1 on any.

    target/debug/dump_cards --grep "" > /tmp/all.tsv
    python3 scripts/audit_land_played.py /tmp/all.tsv [--gate]
"""

import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from audit_counter_kinds import CACHE, oracle_of  # noqa: E402

PLAYS = re.compile(r"when(?:ever)? [^.\n]*\bplays? [^.\n]*\bland\b", re.I)


def main():
    cache = json.load(open(CACHE))
    rows = set()
    for line in open(sys.argv[1]):
        name, _, d = line.rstrip("\n").partition("\t")
        entry = cache.get(name)
        if "LandPlayed" not in d or not isinstance(entry, dict):
            continue
        text = oracle_of(entry)
        if not PLAYS.search(text) or re.search(r"\bland(?:s)? (?:you control )?enters?\b", text):
            continue
        if "TriggerEventAmount" not in d:
            rows.add(name)
    for r in sorted(rows):
        print(r)
    print(f"# {len(rows)} rows")
    if "--gate" in sys.argv and rows:
        sys.exit(1)


if __name__ == "__main__":
    main()
