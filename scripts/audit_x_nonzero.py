#!/usr/bin/env python3
"""Printed "X can't be 0" vs the definition's `x_nonzero`.

CR 107.3 / 601.2b — "X can't be 0" is a cast / activation restriction: the
validator rejects a declared X of 0 only when the spell's or ability's
`x_nonzero` is set (suspend X reads its own `Keyword::Suspend` arm). The
sixty-eighth Commander run found four seated activations without it (Lair of
the Hydra, Gogo, Marath, Aladdin's Lamp). A row names a card whose oracle
prints the sentence and whose definition never sets `x_nonzero` and has no
suspend. `--gate` exits 1 on any row.

    target/debug/dump_cards --grep "" > /tmp/all.tsv
    python3 scripts/audit_x_nonzero.py /tmp/all.tsv [--gate]
"""

import json
import os
import sys

CACHE = os.path.join(os.path.dirname(os.path.abspath(__file__)), ".scryfall_cache.json")

# Reviewed: the sentence binds a cost the field can't scope, with the reason.
REVIEWED = {
    "Thieving Skydiver": "kicker {X}: an X-0 kick does nothing (the ETB gates on X >= 1); the spell's "
    "`x_nonzero` would forbid the unkicked cast",
    "Light Up the Night": "only when cast by flashback; an X-0 flashback removes no loyalty and deals 0/1",
}


def main():
    oracle = json.load(open(CACHE))
    rows = []
    for line in open(sys.argv[1]):
        if "\t" not in line:
            continue
        name, dbg = line.rstrip("\n").split("\t", 1)
        card = oracle.get(name)
        if not isinstance(card, dict) or name in REVIEWED:
            continue
        text = card.get("oracle_text") or " ".join(f.get("oracle_text", "") for f in card.get("card_faces", []))
        if "X can't be 0" in text and "x_nonzero: true" not in dbg and "Suspend" not in dbg:
            rows.append(name)
    for r in sorted(set(rows)):
        print(r)
    print(f"# {len(set(rows))} rows")
    if "--gate" in sys.argv and rows:
        sys.exit(1)


if __name__ == "__main__":
    main()
