#!/usr/bin/env python3
"""Which sets each card is in, how rare it is there, and where it is legal.

Written from Scryfall's file of every printing to two lists the game reads
(`crabomination::printings`):

* `crabomination/src/printings/cards.txt`: a card's name, a letter for each of
  `FORMATS` (l legal, b banned, r restricted, - not in it), and its sets in the
  order they came out, each with the card's rarity there as its last letter.
* `crabomination/src/printings/sets.txt`: a set's code, the day it came out,
  whether one looks for cards by it (+) or it is promos and the like (-), and
  its name. The first line says how recent both lists are.

Run it when a set comes out, or when a card is banned, and then the test
`every_stock_deck_is_legal`: a deck the game deals may have rotated out. It
downloads Scryfall's "default cards" (56 MB on 2026-12-24) unless FILE is one.

Usage:
    python scripts/printings.py [FILE.jsonl.gz]
"""
import gzip
import json
import sys
import tempfile
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parent))
from universes_beyond import NOT_CARDS, REPO, download, get  # noqa: E402

FORMATS = ["standard", "pioneer", "modern", "legacy", "vintage", "pauper", "commander"]
LETTERS = {"not_legal": "-", "banned": "b", "restricted": "r", "legal": "l"}
RARITIES = {"common": "c", "uncommon": "u", "rare": "r", "mythic": "m", "special": "s", "bonus": "s"}
# Sets one looks for cards by. The rest reprint them as promos, or online.
MAIN = {"core", "expansion", "masters", "draft_innovation", "commander", "starter", "funny", "duel_deck",
        "from_the_vault", "premium_deck", "archenemy", "planechase", "box", "spellbook", "arsenal"}


def main() -> None:
    sets = {s["code"]: s for s in json.load(get("https://api.scryfall.com/sets"))["data"]}
    cards = {}
    with tempfile.TemporaryDirectory() as folder:
        path = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(folder) / "default.jsonl.gz"
        if len(sys.argv) < 2:
            download(path)
        with gzip.open(path, "rt", encoding="utf-8") as lines:
            for card in map(json.loads, lines):
                if {card["layout"], card["set_type"]} & NOT_CARDS:
                    continue
                name = card["name"] if card["layout"] == "split" else card["name"].split(" // ")[0]
                legal, printed = cards.setdefault(name, ({}, {}))
                for one in FORMATS:
                    # Two cards of one name: the one a deck may have.
                    letter = LETTERS[card["legalities"][one]]
                    legal[one] = max(legal.get(one, "-"), letter, key="-brl".index)
                here = (card["released_at"], RARITIES[card["rarity"]])
                # Twice in a set, it is as common as it gets.
                printed[card["set"]] = min(printed.get(card["set"], here), here, key=lambda one: "curms".index(one[1]))
    out = REPO / "crabomination/src/printings"
    out.mkdir(exist_ok=True)
    used = set()
    with (out / "cards.txt").open("w", encoding="utf-8") as file:
        for name, (legal, printed) in sorted(cards.items()):
            used.update(printed)
            ordered = sorted(printed.items(), key=lambda item: (item[1][0], item[0]))
            file.write(f"{name}\t{''.join(legal[one] for one in FORMATS)}\t{' '.join(code + rarity for code, (_, rarity) in ordered)}\n")
    released = max(day for _, printed in cards.values() for day, _ in printed.values())
    today = json.load(get("https://api.scryfall.com/bulk-data"))["data"][0]["updated_at"][:10]
    with (out / "sets.txt").open("w", encoding="utf-8") as file:
        file.write(f"{today}\n")
        for code in sorted(used, key=lambda code: (sets[code]["released_at"], code)):
            one = sets[code]
            main_set = one["set_type"] in MAIN and not one["digital"]
            file.write(f"{code}\t{one['released_at']}\t{'+' if main_set else '-'}\t{one['name']}\n")
    print(f"{len(cards)} cards in {len(used)} sets, the last of {released}, as of {today}")


if __name__ == "__main__":
    main()
