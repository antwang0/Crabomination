#!/usr/bin/env python3
"""A teammate is neither "you" nor "an opponent" (CR 102.3).

"Creature you don't control", "each other player" and "your team" read the same as "an opponent controls", "each
opponent" and "you" in a duel or a free-for-all, and not in a team game. A row is a card whose text says one and whose
definition the other. A frozen card is judged by its row in `commander_texts.rs`. `--gate` exits 1 on any row.

    target/debug/dump_cards --grep "" > /tmp/all.tsv
    python3 scripts/audit_teammates.py /tmp/all.tsv [--gate]
"""

import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from audit_counter_kinds import CACHE, oracle_of  # noqa: E402

ROWS = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                    "crabomination_catalog/src/sets/decks/commander_texts.rs")
FOE = re.compile(r"ControlledByOpponent|OpponentControl|opponents: true|ForEachOpponent|EachOpponent\b|OpponentPlayer")
TEAM = re.compile(r"Not\(ControlledByOpponent\)|EachTeammate|ExtraCounterOnPermanents")
# Read and right: what they do to an opponent is another sentence's keyword.
REVIEWED = {
    "Veko, Death's Doorkeeper",
    # A teammate from outside the game, and points nobody else keeps.
    "Better Than One", "Point to the Scoreboard", "Join the Winning Team", "Take the High Ground", "Underdog Racer",
}


def main():
    cache = json.load(open(CACHE, encoding="utf-8"))
    frozen = set(re.findall(r'^        \("([^"]+)",', open(ROWS, encoding="utf-8").read(), re.M))
    out = []
    for line in open(sys.argv[1], encoding="utf-8"):
        if "\t" not in line:
            continue
        name, dbg = line.rstrip("\n").split("\t", 1)
        card = cache.get(name)
        if not isinstance(card, dict) or name in frozen or name in REVIEWED:
            continue
        text = re.sub(r"\([^)]*\)", "", oracle_of(card)).lower()
        says_foe = FOE.search(dbg.replace("Not(ControlledByOpponent)", ""))
        if "opponent" not in text and says_foe:
            m = re.search(r"[^.]*(you don't control|each other player|another player|player other than you)[^.]*", text)
            if m:
                out.append(f"{name}\t{says_foe.group(0)}\t{m.group(0).strip()[:110]}")
        m = re.search(r"[^.]*\b(your team|teammates?)\b[^.]*", text)
        if m and not TEAM.search(dbg):
            out.append(f"{name}\tno team\t{m.group(0).strip()[:110]}")
    print("\n".join(sorted(out)))
    print(f"# {len(out)} rows", file=sys.stderr)
    if "--gate" in sys.argv and out:
        sys.exit(1)


if __name__ == "__main__":
    main()
