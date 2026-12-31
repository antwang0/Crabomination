#!/usr/bin/env python3
"""Rows of a `meta_sweep` relation beside each card's text, those the text explains left out.

    meta_sweep batched > rows.tsv; python3 scripts/sweep_rows.py rows.tsv [-x REGEX] [-m REGEX]

`-x`: left out if the text matches (the relation's own list comes first); `-m`: only if it does.
"""
import argparse
import json
import re
from pathlib import Path

CACHE = Path(__file__).resolve().parent / ".scryfall_cache.json"
EXPLAINED = {
    "batched": r"one or more|first time|once each turn|only once|for the first|twice each turn|second",
    "paired": r"one or more|first time|once each turn|only once|for the first",
    "tokened": r"token|nontoken|card|return (it|that creature)|return them|exile (it|that creature)|its owner",
    "orphaned": r"for as long as|until [^.]{0,40} leaves|as long as",
    "resold": r"for as long as|as long as",
    "offturn": r"your turn|active player|whose turn|combat|attack|main phase|end the turn|this turn|only during|additional|next",
    "infected": r"loses? (\w+ ){0,3}life|lose life|pays? \w+ life|life total|fight|life for|half (his|her|their|your)",
    "warded": r"damage|attach|Enchant |Equip|target|fight|protection|block",
}


def main():
    p = argparse.ArgumentParser()
    p.add_argument("rows")
    p.add_argument("--mode", default="")
    p.add_argument("-x")
    p.add_argument("-m")
    a = p.parse_args()
    text = {}
    for c in json.load(open(CACHE, encoding="utf-8")).values():
        if isinstance(c, dict):
            body = " // ".join(f.get("oracle_text") or "" for f in c.get("card_faces") or [c]).replace("\n", " / ")
            for name in [c["name"], *c["name"].split(" // ")]:
                text.setdefault(name, body)
    skip = [re.compile(r, re.I) for r in (EXPLAINED.get(a.mode), a.x) if r]
    shown = total = 0
    last = None
    for line in open(a.rows, encoding="utf-8"):
        # A panic's message may run over several lines.
        if line.count("\t") < 2:
            continue
        name, ev, row = line.rstrip("\n").split("\t", 2)
        total += 1
        said = re.sub(r"\([^)]*\)", "", text.get(name, "?"))
        # A card of this repository's own has no text to read.
        if name not in text and "PANIC" not in row:
            continue
        if "PANIC" not in row and (any(r.search(said) for r in skip) or a.m and not re.search(a.m, said, re.I)):
            continue
        shown += 1
        if name != last:
            print(f"\n{name}: {said[:700]}")
        last = name
        print(f"  [{ev}] {row[:420]}")
    print(f"\n{shown} of {total} rows")


if __name__ == "__main__":
    main()
