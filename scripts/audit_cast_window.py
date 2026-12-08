#!/usr/bin/env python3
"""Printed cast windows: "Cast this spell only …" vs a definition with no gate.

CR 601.2b — a printed timing restriction is a cast-time legality check. A row
names a card whose oracle prints "Cast this spell only …" and whose definition
carries none of the cast-timing fields (`cast_only_*`, `cast_condition`,
`as_cast_condition`). The fifty-third Commander run found five (Reset untapped
your lands on your own turn). `--gate` exits 1 on any row.

    target/debug/dump_cards --grep "" > /tmp/all.tsv
    python3 scripts/audit_cast_window.py /tmp/all.tsv [--gate]
"""

import json
import os
import re
import sys

CACHE = os.path.join(os.path.dirname(os.path.abspath(__file__)), ".scryfall_cache.json")
GATES = re.compile(
    r"cast_only_(after_blockers|before_blockers|during_combat|before_attackers|before_blockers_step): true"
    r"|cast_condition: Some|as_cast_condition: Some"
)
WINDOW = re.compile(r"Cast this spell only ([^.]*)\.")


def main():
    oracle = json.load(open(CACHE))
    rows = []
    for line in open(sys.argv[1]):
        name, dbg = line.rstrip("\n").split("\t", 1)
        card = oracle.get(name)
        if not isinstance(card, dict):
            continue
        m = WINDOW.search(card.get("oracle_text") or "")
        if m and not GATES.search(dbg):
            rows.append(f"{name} | {m.group(1)}")
    for r in sorted(rows):
        print(r)
    print(f"# {len(rows)} rows")
    if "--gate" in sys.argv and rows:
        sys.exit(1)


if __name__ == "__main__":
    main()
