#!/usr/bin/env python3
"""Which sets each card is in, how rare it is there, and where it is legal.

Written from Scryfall's file of every printing to two lists the game reads
(`crabomination::printings`):

* `crabomination/src/printings/cards.txt`: a card's name, a letter for each of
  `FORMATS` (l legal, b banned, r restricted, - not in it; Pauper Commander's
  restricted cards can only lead a deck), and its sets in the
  order they came out, each with the card's rarity there as its last letter: a
  capital if the set's boosters have it.
* `crabomination/src/printings/sets.txt`: a set's code, the day it came out,
  whether one looks for cards by it (+) or it is promos and the like (-), with
  a b if its boosters are there to be drafted, and its name. The first line
  says how recent both lists are.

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

FORMATS = ["standard", "pioneer", "modern", "legacy", "vintage", "pauper", "commander", "standardbrawl", "oathbreaker",
           "paupercommander"]
LETTERS = {"not_legal": "-", "banned": "b", "restricted": "r", "legal": "l"}
RARITIES = {"common": "c", "uncommon": "u", "rare": "r", "mythic": "m", "special": "s", "bonus": "s"}
# Sets one looks for cards by. The rest reprint them as promos, or online.
MAIN = {"core", "expansion", "masters", "draft_innovation", "commander", "starter", "funny", "duel_deck",
        "from_the_vault", "premium_deck", "archenemy", "planechase", "box", "spellbook", "arsenal"}
# Sets with boosters one drafts, or builds a deck of.
DRAFTED = {"core", "expansion", "masters", "draft_innovation", "starter"}
# Of those types, but with packs for something else, or the cards of another.
NOT_DRAFTED = {"plst", "mb1", "cmb1", "cmb2", "mb2", "mbc", "jmp", "j21", "j22", "j25", "dbl", "sum", "fbb", "4bb",
               "bchr", "ren", "rin", "ana", "anb", "oana", "itp", "big", "mat", "acr"}


def main() -> None:
    sets = {s["code"]: s for s in json.load(get("https://api.scryfall.com/sets"))["data"]}
    cards, basics = {}, set()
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
                found = card["booster"] and "Basic" not in card.get("type_line", "").split(" — ")[0].split()
                here = (card["released_at"], RARITIES[card["rarity"]], found)
                # Twice in a set, it is as common as it gets, in its boosters rather than beside them.
                before = printed.get(card["set"], here)
                printed[card["set"]] = min(before, here, key=lambda one: (not one[2], "curms".index(one[1])))
                if "Basic" in card.get("type_line", ""):
                    basics.add(name)
    drafted = {code for code, one in sets.items() if one["set_type"] in DRAFTED} - NOT_DRAFTED
    # Of the newest sets, the file doesn't say what the boosters have: all but what is also a promo has to do.
    known = {code for _, printed in cards.values() for code, (_, _, found) in printed.items() if found}
    out = REPO / "crabomination/src/printings"
    out.mkdir(exist_ok=True)
    used = set()
    with (out / "cards.txt").open("w", encoding="utf-8") as file:
        for name, (legal, printed) in sorted(cards.items()):
            used.update(printed)
            ordered = sorted(printed.items(), key=lambda item: (item[1][0], item[0]))
            letters = []
            for code, (_, rarity, found) in ordered:
                opened = code in drafted and (found or code not in known) and name not in basics
                letters.append(code + (rarity.upper() if opened else rarity))
            file.write(f"{name}\t{''.join(legal[one] for one in FORMATS)}\t{' '.join(letters)}\n")
    released = max(day for _, printed in cards.values() for day, _, _ in printed.values())
    today = json.load(get("https://api.scryfall.com/bulk-data"))["data"][0]["updated_at"][:10]
    with (out / "sets.txt").open("w", encoding="utf-8") as file:
        file.write(f"{today}\n")
        for code in sorted(used, key=lambda code: (sets[code]["released_at"], code)):
            one = sets[code]
            main_set = one["set_type"] in MAIN and not one["digital"]
            marks = ("+" if main_set else "-") + ("b" if code in drafted else "")
            file.write(f"{code}\t{one['released_at']}\t{marks}\t{one['name']}\n")
    print(f"{len(cards)} cards in {len(used)} sets, the last of {released}, as of {today}")


if __name__ == "__main__":
    main()
