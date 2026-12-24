#!/usr/bin/env python3
"""The cards that decide a Commander deck's bracket, from Scryfall, and the
two-card combos, from Commander Spellbook.

The brackets are Wizards' ("Commander Brackets Beta Update", December 14,
2026; the rules are in `crabomination/src/bracket.rs`). They name the Game
Changers themselves. Mass land denial and extra turns they only describe, so
those are Scryfall's lists of what cards do, less the cards named here. Combos
nobody lists officially: these are the two-card ones that Commander Spellbook
knows and doesn't call casual.

It writes
* `crabomination/src/bracket/cards.txt`: `kind<TAB>card`
* `crabomination/src/bracket/combos.txt`: `card<TAB>card`

Run it after each update of the brackets (in 2027 on March 8, June 21,
October 4 and December 13), and check that the rules are still the same.

Usage:
    python scripts/brackets.py [--combos FILE.json.gz | --no-combos]
"""
import argparse
import gzip
import json
import re
import shutil
import sys
import tempfile
import time
import unicodedata
import urllib.parse
import urllib.request
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
OUT = REPO / "crabomination/src/bracket"

# The Game Changers under "Permanent Fast Mana", which some brackets have less
# of. Scryfall doesn't have the categories.
FAST_MANA = {
    "Ancient Tomb", "Chrome Mox", "Gaea's Cradle", "Gemstone Caverns", "Grim Monolith", "Lion's Eye Diamond",
    "Mana Vault", "Mishra's Workshop", "Mox Amber", "Mox Diamond", "Mox Opal", "Serra's Sanctum",
}
# "Regularly destroy, exile, and bounce other lands, keep lands tapped, or
# change what mana is produced by four or more lands per player without
# replacing them": not one player's lands, nor one at a time or a few.
NOT_MASS_LAND_DENIAL = {
    "Ajani Vengeant", "Avalanche", "Break the Ice", "Curse of the Cabal", "Dovin Baan", "Equipoise",
    "Gideon, Champion of Justice", "Gilt-Leaf Archdruid", "Liliana of the Veil", "Liliana, Dreadhorde General",
    "Nicol Bolas, Planeswalker", "Number Crunch", "Pox", "Price of Glory", "Rakdos the Defiler", "Razing Snidd",
    "Rumbling Crescendo", "Shivan Harvest", "Tsabo's Web", "Volcanic Awakening", "Whims of the Fates",
}
# What Commander Spellbook calls a combo that doesn't win by itself, nor lock
# anybody out: endless triggers for nothing.
CASUAL = "E"


def get(url: str):
    headers = {"User-Agent": "Crabomination/1.0", "Accept": "application/json"}
    return urllib.request.urlopen(urllib.request.Request(url, headers=headers))


def search(query: str) -> list[dict]:
    url = "https://api.scryfall.com/cards/search?unique=cards&q=" + urllib.parse.quote(query)
    cards = []
    while url:
        page = json.load(get(url))
        cards += page["data"]
        url = page.get("next_page")
        time.sleep(0.5)
    return cards


def text(card: dict) -> str:
    return card.get("oracle_text") or "\n".join(face["oracle_text"] for face in card["card_faces"])


def names(card: str) -> set[str]:
    """What the game may call it: by its front face or both, and without its
    accents."""
    out = {card, card.split(" // ")[0]}
    return out | {unicodedata.normalize("NFKD", name).encode("ascii", "ignore").decode() for name in out}


def cards() -> list[tuple[str, str]]:
    changers = {card["name"] for card in search("is:gamechanger")}
    missing = FAST_MANA - changers
    if missing:
        sys.exit(f"no Game Changers any more: {sorted(missing)}. Have the brackets changed?")
    denial = {card["name"] for card in search("otag:mass-land-denial")} - NOT_MASS_LAND_DENIAL
    # Not those that give an opponent one.
    yours = re.compile(r"\btakes? (an|two) extra turn", re.I)
    theirs = re.compile(r"(target opponent|that player|they) takes? an extra turn", re.I)
    turns = {card["name"] for card in search("otag:extra-turn") if yours.search(theirs.sub("", text(card)))}
    kinds = [("fast", changers & FAST_MANA), ("changer", changers - FAST_MANA), ("denial", denial), ("turn", turns)]
    for kind, listed in kinds:
        print(kind, len(listed))
    return [(kind, name) for kind, listed in kinds for card in sorted(listed) for name in sorted(names(card))]


def variants(path: str):
    """Everything in Commander Spellbook's export. It is 830 MB, so one at a
    time."""
    read, buffer = json.JSONDecoder(), ""
    with gzip.open(path, "rt", encoding="utf-8") as body:
        buffer = body.read(1 << 20)
        buffer = buffer[buffer.index('"variants": [') + len('"variants": ['):]
        while not (buffer := buffer.lstrip(", \n")).startswith("]"):
            try:
                variant, end = read.raw_decode(buffer)
            except json.JSONDecodeError:
                if not (more := body.read(1 << 22)):
                    raise
                buffer += more
                continue
            buffer = buffer[end:]
            yield variant


def combos(path: str) -> list[tuple[str, str]]:
    """Every pair that needs no third card."""
    pairs = set()
    for variant in variants(path):
        uses = variant["uses"]
        whole = len(uses) == 2 and not variant["requires"] and all(use["quantity"] == 1 for use in uses)
        if whole and variant["status"] == "OK" and variant["legalities"]["commander"] and variant["bracketTag"] != CASUAL:
            pairs.add(tuple(sorted(use["card"]["name"] for use in uses)))
    print("combo", len(pairs))
    return sorted({tuple(sorted((x, y))) for a, b in pairs for x in names(a) for y in names(b)})


def main() -> None:
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument("--combos", help="Commander Spellbook's variants.json.gz, if it is here already")
    args.add_argument("--no-combos", action="store_true", help="leave the combos as they are")
    args = args.parse_args()
    OUT.mkdir(exist_ok=True)
    lists = {"cards.txt": cards()}
    if args.combos:
        lists["combos.txt"] = combos(args.combos)
    elif not args.no_combos:
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "variants.json.gz"
            with get("https://json.commanderspellbook.com/variants.json.gz") as body, path.open("wb") as out:
                shutil.copyfileobj(body, out)
            lists["combos.txt"] = combos(path)
    for name, rows in lists.items():
        (OUT / name).write_text("".join("\t".join(row) + "\n" for row in rows), encoding="utf-8")


if __name__ == "__main__":
    main()
