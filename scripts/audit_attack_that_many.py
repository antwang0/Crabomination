#!/usr/bin/env python3
"""Printed "whenever you attack with one or more … that many" vs a live recount.

CR 603.2 — "that many" in an attack trigger is the attackers declared, fixed as
it triggers (Grand Warlord Radha's and Varina's rulings: one that has left
combat still counts). The engine fixes it in `TriggerEventAmount` when the
trigger's filter is `AttackedWithCreatureMatching`; a body that recounts
`IsAttacking` at resolution misses removed attackers. The fifty-sixth Commander
run found nine. A row names a card whose oracle prints such a sentence and
whose definition never reads `TriggerEventAmount`. `--gate` exits 1 on any row.

    target/debug/dump_cards --grep "" > /tmp/all.tsv
    python3 scripts/audit_attack_that_many.py /tmp/all.tsv [--gate]
"""

import json
import os
import re
import sys

CACHE = os.path.join(os.path.dirname(os.path.abspath(__file__)), ".scryfall_cache.json")
PRINTED = re.compile(r"[Ww]henever (?:you attack with one or more|one or more [^.,]* attack\b)[^.]*\bthat (?:many|much)\b")

# Reviewed: "that many" there is not the attacker count, with the reason.
REVIEWED = {
    "Basri Ket": "−2's delayed trigger fires once per attacking nontoken creature — the same count",
    "Poetic Ingenuity": "one trigger per attacking Dinosaur, one Treasure each — the same count",
}


def main():
    oracle = json.load(open(CACHE))
    rows = []
    for line in open(sys.argv[1]):
        name, dbg = line.rstrip("\n").split("\t", 1)
        card = oracle.get(name)
        if not isinstance(card, dict) or name in REVIEWED:
            continue
        text = card.get("oracle_text") or " ".join(f.get("oracle_text", "") for f in card.get("card_faces", []))
        m = PRINTED.search(text)
        if m and "TriggerEventAmount" not in dbg:
            rows.append(f"{name} | {m.group(0)[:120]}")
    for r in sorted(set(rows)):
        print(r)
    print(f"# {len(set(rows))} rows")
    if "--gate" in sys.argv and rows:
        sys.exit(1)


if __name__ == "__main__":
    main()
