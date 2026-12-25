#!/usr/bin/env python3
"""An attachment's own "whenever enchanted / equipped creature …" given to its host.

CR 603.3a: such a trigger is the attachment's: its controller controls it and
it is the source. `EquipBonus::triggered_abilities` without
`triggers_on_equipment` is an ability the host *has* (CR 702.6e), right only
for one printed in quotes. A row names a card with a bonus trigger, no flag and
no quoted ability. `--gate` exits 1 on any row.

    python3 scripts/audit_attachment_trigger.py [--gate]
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
QUOTED = re.compile(r"[\"“](?:When|Whenever|At) ")
OWN = re.compile(r"(?:When(?:ever)?|or) (?:enchanted|equipped|fortified) |of (?:enchanted|equipped|fortified) \w+'s controller")
REVIEWED = {
    "Simian Sling": "frozen (cube): a commander_texts row",
    "Aegis of the Legion": "the bearer has mentor; the shield counter is folded into it",
}


def literal(text, start):
    depth = 0
    for i in range(start, len(text)):
        depth += {"{": 1, "}": -1}.get(text[i], 0)
        if depth == 0:
            return text[start:i]
    return text[start:]


def rows():
    cache = json.load(open(os.path.join(ROOT, "scripts", ".scryfall_cache.json"), encoding="utf-8"))
    for path in sorted(glob.glob(os.path.join(ROOT, "crabomination_catalog/src/sets/**/*.rs"), recursive=True)):
        text = open(path, encoding="utf-8").read()
        if "EquipBonus" not in text:
            continue
        for m in FACTORY.finditer(text):
            body = m.group(0)
            bonuses = [literal(body, b.end() - 1) for b in re.finditer(r"\bEquipBonus \{", body)]
            if not any(re.search(r"\btriggered_abilities: (?!vec!\[\])", b) for b in bonuses) or "triggers_on_equipment: true" in body:
                continue
            hit = printed_name.match(m.group(1), body)
            card = cache.get(hit.group(1)) if hit else None
            if not isinstance(card, dict) or card["name"] in REVIEWED:
                continue
            printed = "\n".join(f.get("oracle_text") or "" for f in card.get("card_faces") or [card])
            if not QUOTED.search(printed) and OWN.search(re.sub(r"\([^)]*\)", "", printed)):
                yield f"{os.path.relpath(path, ROOT)}::{m.group(1)}: {card['name']}"


def main():
    found = list(rows())
    print("\n".join(found))
    print(f"{len(found)} attachment trigger(s) given to the host")
    if "--gate" in sys.argv and found:
        sys.exit(1)


if __name__ == "__main__":
    main()
