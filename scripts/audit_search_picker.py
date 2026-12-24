#!/usr/bin/env python3
"""Printed "search target player's / opponent's library" vs a picker-blind search.

CR 701.23a — whoever is told to search makes the picks. `Search` /
`SearchUpToN` route every pick to their `who`, so a card that searches *another*
player's library through them hands the choice to that library's owner (the
fifty-sixth Commander run: Denying Wind, Life's Finale, Praetor's Grasp and
three more). The picker-aware shapes are `SearchPickedBy { picker }` and
`shortcut::search_their_library_up_to`. A row names a card whose oracle prints
such a search and whose definition has none of them. `--gate` exits 1 on any row.

    target/debug/dump_cards --grep "" > /tmp/all.tsv
    python3 scripts/audit_search_picker.py /tmp/all.tsv [--gate]
"""

import json
import os
import re
import sys

CACHE = os.path.join(os.path.dirname(os.path.abspath(__file__)), ".scryfall_cache.json")
PRINTED = re.compile(
    r"(?<!may )\bsearch (?:target (?:player|opponent)'s|that player's|each opponent's|an opponent's|"
    r"defending player's|its owner's|its controller's) library",
    re.I,
)
PICKER_AWARE = re.compile(
    r"SearchPickedBy|SearchTheirLibraryAgainstNamedCard|SearchOpponentLibraryForSameName|"
    r"SearchTargetLibraryForSameName|EachOpponentSearch|SearchLibraryExileAllNamed"
)

# Reviewed: the printed search is right through another shape, with the reason.
REVIEWED = {
    "Haunting Echoes": "exiles all same-named cards — no pick",
    "Head Games": "`Effect::HeadGames` asks the caster (CR 701.23a)",
    "Jester's Mask": "`Effect::HeadGames` again: the caster searches (CR 701.23a)",
    "Knowledge Exploitation": "`ChooseOneAmong { chooser: You }` over their library",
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
        if m and not PICKER_AWARE.search(dbg):
            rows.append(f"{name} | {m.group(0)}")
    for r in sorted(set(rows)):
        print(r)
    print(f"# {len(set(rows))} rows")
    if "--gate" in sys.argv and rows:
        sys.exit(1)


if __name__ == "__main__":
    main()
