#!/usr/bin/env python3
"""Arena's own cards the catalog lacks, and the spellbooks behind them.

    python3 scripts/digital_gaps.py              # missing cards, one a line
    python3 scripts/digital_gaps.py --mechanic   # ... counted by mechanic
    python3 scripts/digital_gaps.py --book "Cursebound Witch"

Scryfall's bulk export doesn't say what is in a spellbook; its search does
(`spellbook:"<card>"`). Rebalanced twins ("A-...") are left out: they share
their paper card's name. The lists in `decks/alchemy_books.rs` come from here.
"""

import collections
import json
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

from set_gaps import _CTX

ROOT = Path(__file__).resolve().parent.parent
QUOTED = re.compile(r'"((?:[^"\\\n]|\\.)*)"')
MECHANICS = {
    "perpetual": r"perpetual", "conjure": r"\bconjure", "seek": r"\bseeks?\b", "spellbook": r"spellbook",
    "specialize": r"specialize", "boon": r"\bboon\b", "intensity": r"intensit|intensif", "heist": r"\bheist",
    "double team": r"double team", "prismatic": r"prismatic", "incorporate": r"incorporate",
}


def search(query):
    url = "https://api.scryfall.com/cards/search?" + urllib.parse.urlencode({"q": query})
    while url:
        req = urllib.request.Request(url, headers={"User-Agent": "crab/1.0", "Accept": "application/json"})
        try:
            with urllib.request.urlopen(req, timeout=30, context=_CTX) as r:
                page = json.load(r)
        except urllib.error.HTTPError as e:
            if e.code == 404:  # nothing matches
                return
            raise
        yield from page["data"]
        url = page.get("next_page")
        time.sleep(0.1)


def catalog_names():
    names = set()
    for p in (ROOT / "crabomination_catalog/src/sets").rglob("*.rs"):
        if p.name != "alchemy_books.rs":
            names |= {n.replace('\\"', '"') for n in QUOTED.findall(p.read_text(encoding="utf-8"))}
    return names


def oracle(card):
    return card.get("oracle_text") or " // ".join(f.get("oracle_text", "") for f in card.get("card_faces", []))


def main():
    if "--book" in sys.argv:
        for c in search(f'spellbook:"{sys.argv[sys.argv.index("--book") + 1]}"'):
            print(c["name"])
        return
    have = catalog_names()
    # A set's own spellbook-only and rebalanced printings aside.
    missing = [
        c for c in search("in:arena -in:paper -is:rebalanced")
        if c["name"].split(" // ")[0] not in have and c["name"] not in have
    ]
    if "--mechanic" in sys.argv:
        tally = collections.Counter()
        for c in missing:
            hits = [k for k, pat in MECHANICS.items() if re.search(pat, oracle(c), re.I)]
            tally["+".join(hits) or "none"] += 1
        for k, n in tally.most_common():
            print(f"{n:4} {k}")
    else:
        for c in missing:
            print(f"{c['name']}  {c.get('mana_cost', '')}  {c['type_line']}  | {oracle(c)}".replace("\n", " / "))
    print(f"# {len(missing)} missing", file=sys.stderr)


if __name__ == "__main__":
    main()
