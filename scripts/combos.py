#!/usr/bin/env python3
"""The combos that the deck builder looks for in a deck, from Commander Spellbook
(https://commanderspellbook.com).

It writes `crabomination/src/combos/list.txt`, three lists with an empty line after
each of the first two:
* what combos do, such as "Infinite damage", one a line;
* the cards they are made of, `name<TAB>Commander Spellbook's number for it`;
* the combos, the one in the most decks first: `card card ...<TAB>result result ...`,
  each by its place in the list above. A card with `!` has to be the commander.

It leaves out those that need a card of some kind rather than a certain one, those with
cards the game doesn't have, and those of three cards or more that hardly anybody plays.

Run it after a set, when `scripts/printings.py` has.

Usage:
    python scripts/combos.py [variants.json.gz]
"""
import argparse
import shutil
import sys
import tempfile
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from brackets import REPO, get, names, variants  # noqa: E402

OUT = REPO / "crabomination/src/combos/list.txt"
PRINTINGS = REPO / "crabomination/src/printings/cards.txt"

MOST_CARDS = 5
# In so many decks at least.
PLAYED = 10
# Of what a combo does, the best so many are named.
RESULTS = 3


def rank(result: dict) -> tuple[bool, int]:
    """What wins a game comes first, and what only helps something else last."""
    name = result["name"].lower()
    wins = "win the game" in name or "loses the game" in name or "lose the game" in name
    return not wins, "SCH".find(result["status"])


def read(path: str) -> list[tuple[int, list[tuple[str, int, bool]], list[str]]]:
    known = {line.split("\t")[0] for line in PRINTINGS.read_text(encoding="utf-8").splitlines()}
    combos = {}
    for v in variants(path):
        uses, played = v["uses"], v["popularity"] or 0
        if v["status"] != "OK" or v["spoiler"] or v["requires"] or not any(v["legalities"].values()):
            continue
        if len(uses) > MOST_CARDS or len(uses) > 2 and played < PLAYED or any(use["quantity"] > 1 for use in uses):
            continue
        cards = []
        for use in uses:
            if name := next(iter(sorted(names(use["card"]["name"]) & known)), None):
                cards.append((name, use["card"]["id"], use["mustBeCommander"]))
        if len(cards) < len(uses):
            continue
        makes = [made["feature"] for made in v["produces"]]
        # One that has no effect worth the name by itself is known by what it does over and over.
        makes = [m["name"].replace("Land Denial", "land denial") for m in sorted(makes, key=rank)]
        cards.sort(key=lambda card: card[1])
        key = tuple(number for _, number, _ in cards)
        if key not in combos or combos[key][0] < played:
            combos[key] = (played, cards, makes[:RESULTS])
    return sorted(combos.values(), key=lambda combo: (-combo[0], len(combo[1]), combo[1]))


def write(combos: list) -> str:
    def places(counted: Counter) -> dict:
        return {what: place for place, (what, _) in enumerate(sorted(counted.items(), key=lambda c: (-c[1], c[0])))}

    results = places(Counter(result for _, _, makes in combos for result in makes))
    cards = places(Counter((name, number) for _, pieces, _ in combos for name, number, _ in pieces))
    lines = list(results) + [""] + [f"{name}\t{number}" for name, number in cards] + [""]
    for _, pieces, makes in combos:
        of = " ".join("!" * leads + str(cards[name, number]) for name, number, leads in pieces)
        lines.append(f"{of}\t{' '.join(str(results[result]) for result in makes)}")
    print(f"{len(combos)} combos of {len(cards)} cards, with {len(results)} results")
    return "\n".join(lines) + "\n"


def main() -> None:
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument("file", nargs="?", help="Commander Spellbook's variants.json.gz, if it is here already")
    args = args.parse_args()
    with tempfile.TemporaryDirectory() as folder:
        path = args.file or str(Path(folder) / "variants.json.gz")
        if not args.file:
            with get("https://json.commanderspellbook.com/variants.json.gz") as body, open(path, "wb") as out:
                shutil.copyfileobj(body, out)
        text = write(read(path))
    OUT.parent.mkdir(exist_ok=True)
    OUT.write_text(text, encoding="utf-8")


if __name__ == "__main__":
    main()
