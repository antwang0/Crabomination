#!/usr/bin/env python3
"""Printed "Activate only during / if / before …" vs `ActivatedAbility::condition`
(exploratory; CR 602.5b). Counts the printed timing/state restrictions per card
against activated abilities whose `condition` is `Some` ("as a sorcery" and
"once each turn" are `audit_activated_costs.py`'s). Found Angus Mackenzie's fog
activatable after combat damage.

    target/release-fast/dump_cards --grep "" > /tmp/all.tsv
    python3 scripts/audit_activation_condition.py /tmp/all.tsv
"""
import json
import os
import re
import sys

CACHE = os.path.join(os.path.dirname(os.path.abspath(__file__)), ".scryfall_cache.json")
# Read: the restriction is carried elsewhere — a graveyard-zone activation
# (Carrionette, Glory, Loathsome Troll, Skyblade's Boon), a target filter that only exists
# after blocks (Trap Runner's `IsUnblocked`), a tap-the-host cost (Veteran's
# Voice), a loyalty-ability gate (Jace, Reality Sculptor).
REVIEWED = {"Carrionette", "Glory", "Loathsome Troll", "Skyblade's Boon", "Trap Runner", "Veteran's Voice",
            "Jace, Reality Sculptor"}


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    cache = {k: v for k, v in json.load(open(CACHE, encoding="utf-8")).items() if isinstance(v, dict)}
    rows = []
    for line in open(sys.argv[1], encoding="utf-8"):
        name, dbg = line.rstrip("\n").split("\t", 1)
        card = cache.get(name)
        if not card or card.get("card_faces") or name in REVIEWED:
            continue
        o = re.sub(r'"[^"]*"', "", re.sub(r"\([^)]*\)", "", card.get("oracle_text") or ""))
        printed = len(re.findall(r"Activate (?:this ability )?only (?:during|if|before|while|when|from)", o))
        have = len(re.findall(r"emblem_ability: \w+, condition: Some", dbg))
        if printed > have:
            rows.append(f"{name:45} {have}/{printed}")
    print("\n".join(sorted(rows)))
    print(f"{len(rows)} rows", file=sys.stderr)


main()
