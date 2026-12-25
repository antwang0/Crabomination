#!/usr/bin/env python3
"""A cost "Sacrifice a creature:" whose own source could pay it, and can't.

`sac_other_filter` leaves the source out unless `sac_other_may_be_source` is
set, which is right for "Sacrifice another creature:" only. A row names a card
that prints "Sacrifice a [type]:" in an ability of a permanent of that type
and doesn't set the flag. `--gate` exits 1 on any row.

    python3 scripts/audit_sac_source.py [--gate]
"""

import glob
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import printed_name  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FACTORY = re.compile(r"^pub fn (\w+)\(\) -> CardDefinition \{.*?^\}", re.M | re.S)
COST = re.compile(r"^[^\"\n:]*?[Ss]acrifice an? ([A-Za-z ]+?)(?: you control)?(?:,[^:\n]*)?:", re.M)
# Printed on a permanent that can't have the quality the cost asks for.
REVIEWED = {
    "Towering Titan": "'with defender': the Titan prints none",
    "Tymaret, the Murder King": "the graveyard ability; the other says 'another'",
    "Urborg Panther": "names Feral Shadow",
}


def rows():
    cache = json.load(open(os.path.join(ROOT, "scripts", ".scryfall_cache.json"), encoding="utf-8"))
    for path in sorted(glob.glob(os.path.join(ROOT, "crabomination_catalog/src/sets/**/*.rs"), recursive=True)):
        text = open(path, encoding="utf-8").read()
        if "sac_other_filter" not in text:
            continue
        for m in FACTORY.finditer(text):
            body = m.group(0)
            if "sac_other_may_be_source" in body:
                continue
            # A cost paid from the graveyard has no source on the battlefield.
            if body.count("sac_other_filter") <= body.count("from_graveyard: true"):
                continue
            hit = printed_name.match(m.group(1), body)
            card = cache.get(hit.group(1)) if hit else None
            if not isinstance(card, dict):
                continue
            for face in card.get("card_faces") or [card]:
                types = set(re.findall(r"\w+", face.get("type_line") or card.get("type_line") or ""))
                if "Vanguard" not in types:
                    types.add("Permanent")
                for cost in COST.findall(face.get("oracle_text") or ""):
                    words = cost.split()
                    named = [w.capitalize() for w in words if w != "or"]
                    # "[type] or [type]": either will do. Else every word must fit;
                    # a state ("suspected", "modified") any creature can be in.
                    fits = any if "or" in words else all
                    if "another" in words or card["name"] in REVIEWED:
                        continue
                    if fits(w in types or w in ("Suspected", "Modified") for w in named):
                        yield card["name"], cost, os.path.relpath(path, ROOT)


def main():
    found = sorted(set(rows()))
    for name, cost, path in found:
        print(f"{name}: \"Sacrifice a {cost}:\" can't take the source ({path})")
    print(f"# {len(found)} rows")
    sys.exit(1 if found and "--gate" in sys.argv else 0)


if __name__ == "__main__":
    main()
