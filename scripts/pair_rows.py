#!/usr/bin/env python3
"""`meta_sweep legion`'s rows a card's text doesn't explain: "a creature attacks" is once a creature, "one or more" once.

    meta_sweep legion > rows.tsv; python3 scripts/pair_rows.py rows.tsv
"""
import json
import re
import sys
from pathlib import Path

CACHE = Path(__file__).resolve().parent / ".scryfall_cache.json"
VERB = {"attack": r"attack", "hit": r"deals? (combat )?damage|dealt (combat )?damage|damage", "blocked": r"block"}
ONCE = r"one or more|whenever you attack|only once|once each turn|first time|attacks? alone|attack with|you.re attacked|two or more|three or more"


def main():
    text = {}
    for c in json.load(open(CACHE, encoding="utf-8")).values():
        if isinstance(c, dict):
            body = "\n".join(f.get("oracle_text") or "" for f in c.get("card_faces") or [c])
            for name in [c["name"], *c["name"].split(" // ")]:
                text.setdefault(name, body)
    shown = total = 0
    for line in open(sys.argv[1], encoding="utf-8"):
        if line.count("\t") < 2:
            continue
        name, ev, row = line.rstrip("\n").split("\t", 2)
        total += 1
        m = re.fullmatch(r"one (\d+), two (\d+)", row)
        verb = VERB[ev.removeprefix("o-")]
        lines = [s for s in text.get(name, "").split("\n") if re.search(r"\bwhen(ever)?\b", s, re.I) and re.search(verb, s, re.I)]
        if not m or not lines:
            print(f"? {name} [{ev}] {row}: {text.get(name, '?')[:300]!r}") if text.get(name) else None
            shown += bool(text.get(name))
            continue
        one, two = map(int, m.groups())
        once = [bool(re.search(ONCE, s, re.I)) for s in lines]
        if two == 2 * one and one and not all(once) or two == one and any(once):
            continue
        shown += 1
        print(f"{name} [{ev}] {row}: {' / '.join(lines)[:400]}")
    print(f"\n{shown} of {total} rows")


if __name__ == "__main__":
    main()
