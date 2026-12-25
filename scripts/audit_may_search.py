#!/usr/bin/env python3
"""Printed "you may search your library" with no "may" in the definition.

A search that can't happen (Leonin Arbiter, Stranglehold) still does its "then shuffle"; a player who "may search" can't
choose to, so nothing shuffles (both cards' rulings), and a person may decline outright. `shortcut::may_search` says so
(82 cards didn't, 2026-12-25). A row names a card whose oracle prints it and whose definition holds a bare search.
`--gate` exits 1 on any row.

    target/debug/dump_cards --grep "" > /tmp/all.tsv
    python3 scripts/audit_may_search.py /tmp/all.tsv [--gate]
"""

import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
CACHE = os.path.join(HERE, ".scryfall_cache.json")
FROZEN = os.path.join(HERE, "..", "crabomination_catalog", "src", "sets", "decks", "commander_texts.rs")
PRINTED = re.compile(r"\bmay search (?:your|their) library\b", re.I)
BARE = re.compile(r"\bSearch(?:UpToN|AnyNumber)? \{ who")
MAY = re.compile(r"may: true|May[A-Z]\w* \{|OptionalTargets|optional: true|min_targets: 0|Tempting|VoteOption")

# Reviewed: the "may" is said another way.
REVIEWED = {}


def main():
    oracle = json.load(open(CACHE))
    frozen = set(re.findall(r'\n        \("((?:[^"\\]|\\.)*)", ', open(FROZEN, encoding="utf-8").read()))
    rows = set()
    for line in open(sys.argv[1]):
        name, dbg = line.rstrip("\n").split("\t", 1)
        card = oracle.get(name)
        if not isinstance(card, dict) or name in REVIEWED or name in frozen:
            continue
        text = card.get("oracle_text") or " ".join(f.get("oracle_text", "") for f in card.get("card_faces", []))
        if PRINTED.search(re.sub(r"\([^)]*\)", "", text)) and BARE.search(dbg) and not MAY.search(dbg):
            rows.add(name)
    for r in sorted(rows):
        print(r)
    print(f"# {len(rows)} rows")
    if "--gate" in sys.argv and rows:
        sys.exit(1)


if __name__ == "__main__":
    main()
