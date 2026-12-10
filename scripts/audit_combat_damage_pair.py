#!/usr/bin/env python3
"""Printed "deals combat damage" (no recipient) written as paired triggers.

CR 510.2 — combat damage is dealt simultaneously, and a trigger that names no
recipient fires once per dealer per damage step. The engine's
`EventKind::DealsCombatDamage` is that event (amount the total, planeswalkers
included). A definition that pairs `DealsCombatDamageToPlayer` with
`DealsCombatDamageToCreature` fires twice for a trampler and never for a
planeswalker; the sixty-eighth Commander run found four (Lost Jitte, Five-Alarm
Fire, Leyline Phantom, The Aetherspark). `--gate` exits 1 on any row.

    target/debug/dump_cards --grep "" > /tmp/all.tsv
    python3 scripts/audit_combat_damage_pair.py /tmp/all.tsv [--gate]
"""

import json
import os
import re
import sys

CACHE = os.path.join(os.path.dirname(os.path.abspath(__file__)), ".scryfall_cache.json")
PRINTED = re.compile(r"deals combat damage(?! to)")

# Reviewed: kept as a pair, with the reason.
REVIEWED = {
    "Umezawa's Jitte": "cube pool (frozen for nets); the fix is in ENGINE_BACKLOG's frozen pile",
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
        if PRINTED.search(text) and "DealsCombatDamageToPlayer" in dbg and "DealsCombatDamageToCreature" in dbg:
            rows.append(name)
    for r in sorted(set(rows)):
        print(r)
    print(f"# {len(set(rows))} rows")
    if "--gate" in sys.argv and rows:
        sys.exit(1)


if __name__ == "__main__":
    main()
