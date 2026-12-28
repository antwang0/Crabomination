#!/usr/bin/env python3
"""Printed "any number of target …" / "X target …" over a definition declaring fewer than 20 slots.

CR 115.1 / 601.2c — "any number" and an unbounded X have no ceiling; the
catalog's convention is 20 slots (`max_targets: 20`), with X bounded at
resolution by `TargetsExactlyX` / `CapTargetsAt`. The slot count caps the bot's
fill (`auto_targets_for_effect_all_slots`), so an 8-slot "any number" (Eerie
Interlude, Clever Concealment, Curse of the Swine — the seventy-second
Commander run fixed 124) blinked at most eight. Divided damage and distributed
counters are skipped — each target takes at least one, so the amount is the
ceiling. A row is a card whose oracle prints such a sentence and whose every
declared `max_targets` is below 20. `--gate` exits 1 on any row.

    target/debug/dump_cards --grep "" > /tmp/all.tsv
    python3 scripts/audit_any_number_slots.py /tmp/all.tsv [--gate]
"""

import json
import os
import re
import sys

CACHE = os.path.join(os.path.dirname(os.path.abspath(__file__)), ".scryfall_cache.json")
PRINTED = re.compile(r"[^.\n]*(?:[Aa]ny number of (?:other )?target|\bX target)[^.\n]*")
# A divided / distributed amount that is a printed number is its own target
# ceiling; an X or "equal to" amount is not (Fire Covenant's X life).
FIXED_SPLIT = re.compile(r"\b\d+ (?:damage|\+1/\+1 counters?|counters?) (?:divided|distributed)|distribute (?!X\b)\w+ ", re.I)
SHARED = re.compile(r"total mana value|total power|different|equal toughness|prevent the next", re.I)

# Reviewed: the slot count is right or the card waits, with the reason.
REVIEWED = {
    "Will of the Abzan": "\"any number of target opponents\": 7 is every opponent in an 8-seat pod, and the "
    "slot count places the second mode's target (bot::will_of_the_abzan_both_modes_is_a_castable_candidate)",
    "Winter Blast": "no X wrapper: the slots are the only bound until the body reads X (0 seats)",
    "Serene Sunset": "no X wrapper: the slots are the only bound until the body reads X (0 seats)",
}
# Frozen pools (cube / sos / fra / draft): land at the next net retrain.
FROZEN = {"Conflagrate", "Fireball", "Court of Cunning", "Kozilek's Command", "Paradoxical Outcome", "Rabid Attack", "Candelabra of Tawnos"}


def main():
    oracle = json.load(open(CACHE))
    rows = []
    for line in open(sys.argv[1]):
        name, dbg = line.rstrip("\n").split("\t", 1)
        card = oracle.get(name)
        if not isinstance(card, dict) or name in REVIEWED or name in FROZEN:
            continue
        text = card.get("oracle_text") or "\n".join(f.get("oracle_text", "") for f in card.get("card_faces", []))
        # (`PRINTED` starts at every letter of a sentence: only where it can hit.)
        if "ny number of " not in text and "X target" not in text:
            continue
        hits = [
            s for s in PRINTED.findall(text)
            if not SHARED.search(s) and not (re.search(r"divided|distribute", s, re.I) and FIXED_SPLIT.search(s))
        ]
        caps = [int(n) for n in re.findall(r"max_targets: (\d+)", dbg)]
        if hits and caps and max(caps) < 20:
            rows.append(f"{name} | {caps} | {hits[0].strip()[:100]}")
    for r in sorted(set(rows)):
        print(r)
    print(f"# {len(set(rows))} rows")
    if "--gate" in sys.argv and rows:
        sys.exit(1)


if __name__ == "__main__":
    main()
