#!/usr/bin/env python3
"""Damage bound to the wrong object, four shapes a second read of the catalog found (two-hundred-twenty-fifth).

- `victim`: a `SelfSource` "deals (combat) damage to a creature" trigger whose body names
  `Selector::TriggerSource`. The damaged creature is slot 0; the subject is nobody (Voracious Cobra).
- `dealer`: `R::DealtDamageThisTurn` (was dealt) where the text says "that dealt damage" (Avenging Arrow).
- `bite`: "target creature you control deals damage" as the spell's own `DealDamage` (Animist's Might).
- `attached`: "all Auras (or Equipment) attached" over a bare `Selector::AttachedToMe` (Hubris).

    python3 scripts/audit_damage_binding.py [--gate]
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
REVIEWED = {
    "Rabid Bite": "frozen (cube): a commander_texts row",
    "Fires of Mount Doom": "the Equipment test is on each attachment, inside the walk",
}
TRIGGER = re.compile(r"EventKind::Deals(?:Combat)?DamageToCreature, EventScope::SelfSource\)(.*?)(?=TriggeredAbility \{|\Z)", re.S)
NARROWED = re.compile(r"inner: \S*\(?Selector::AttachedToMe")


def shapes(body, printed):
    code = re.sub(r"//.*", "", body)
    for m in TRIGGER.finditer(code):
        if "Selector::TriggerSource" in m.group(1):
            yield "victim"
    if re.search(r"DealtDamageThisTurn\b", code) and re.search(r"that dealt damage", printed):
        yield "dealer"
    if (
        re.search(r"[Tt]arget creature you control deals damage", printed)
        and "DealDamage {" in code
        and not re.search(r"DealDamageFrom|EachDealsDamage", code)
    ):
        yield "bite"
    if (
        "Selector::AttachedToMe" in code
        and not NARROWED.search(code)
        and re.search(r"all (?:Auras|Equipment) attached to (?!.*Auras and Equipment)", printed)
    ):
        yield "attached"


def rows():
    cache = json.load(open(os.path.join(ROOT, "scripts", ".scryfall_cache.json"), encoding="utf-8"))
    for path in sorted(glob.glob(os.path.join(ROOT, "crabomination_catalog/src/sets/**/*.rs"), recursive=True)):
        text = open(path, encoding="utf-8").read()
        for m in FACTORY.finditer(text):
            body = m.group(0)
            if not re.search(r"DamageToCreature|DealtDamageThisTurn|DealDamage \{|AttachedToMe", body):
                continue
            hit = printed_name.match(m.group(1), body)
            card = cache.get(hit.group(1)) if hit else None
            if not isinstance(card, dict) or card["name"] in REVIEWED:
                continue
            printed = "\n".join(f.get("oracle_text") or "" for f in card.get("card_faces") or [card])
            for shape in shapes(body, printed):
                yield f"{shape}: {os.path.relpath(path, ROOT)}::{m.group(1)} ({card['name']})"


def main():
    found = list(rows())
    print("\n".join(found))
    print(f"{len(found)} damage effect(s) bound to the wrong object")
    if "--gate" in sys.argv and found:
        sys.exit(1)


if __name__ == "__main__":
    main()
