#!/usr/bin/env python3
"""The rows of `meta_sweep`'s lock and doubler modes that a card's own text doesn't explain, with that text.

    meta_sweep nodraw > rows.tsv; python3 scripts/lock_rows.py nodraw rows.tsv
"""
import json
import re
import sys
from pathlib import Path

CACHE = Path(__file__).resolve().parent / ".scryfall_cache.json"
# A row whose text matches is what the card prints.
EXPLAINED = {
    "nodraw": r"into (your|their|its owner's) hands?|to (your|their) hand|seek|conjure",
    "nosearch": r"look at|reveal|draw|exile the top|explore|discover|cascade|manifest|cloak|seek|top (\w+ )?cards?|connive|learn|ponder",
    "onedraw": r"into (your|their|its owner's) hands?|to (your|their) hand",
    "nosac": r"destroy|damage|-\d+/-\d+|-X/-X|toughness|can't cause|loses all|fight|attack|0/0|deathtouch|blight|exchange",
    "lasting": r"sacrific|-\d+/-\d+|-X/-X|toughness|counter|\d/\d|blight|loses all",
    "twodamage": r"loses? (\w+ )?(\w+ )?life|lose life|life total",
}


def main(mode, path):
    cache = json.load(open(CACHE, encoding="utf-8"))
    text = {}
    for c in cache.values():
        if not isinstance(c, dict):
            continue
        faces = c.get("card_faces") or [c]
        body = " // ".join((f.get("oracle_text") or "") for f in faces).replace("\n", " / ")
        for n in [c["name"], *(f.get("name", "") for f in faces)]:
            text[n] = body
    keep = {}
    for line in open(path, encoding="utf-8"):
        name, ev, row = line.rstrip("\n").split("\t", 2)
        if mode in EXPLAINED and re.search(EXPLAINED[mode], text.get(name, ""), re.I):
            continue
        keep.setdefault(name, []).append(f"{ev}: {row}")
    for name, rows in sorted(keep.items()):
        print(f"{name}\n   {rows[0][:300]}" + (f"  (+{len(rows) - 1})" if rows[1:] else "") + f"\n   {text.get(name, '?')[:500]}")
    print(len(keep), "cards", file=sys.stderr)


main(*sys.argv[1:])
