#!/usr/bin/env python3
"""Which cards are Universes Beyond, from Scryfall's file of every printing.

The game's card definitions don't say where a card was printed, so two lists
are written down:

* `crabomination_base/src/universes_beyond.txt`: every card with no printing
  outside Universes Beyond. A table can ban these
  (`TableSettings::no_universes_beyond`).
* `crabomination_art/src/crossover_printings.txt`: every card with such a
  printing and another one. A picture of one that was downloaded before
  2026-12-24 may be of the wrong printing (`Stored`).

A card that Universes Beyond only reprints is in the second list. So is one
Magic Arena has in Magic's own world under the same name (Through the
Omenpaths). Dungeons & Dragons isn't Universes Beyond.

Run it when a new Universes Beyond product is out. It downloads Scryfall's
"default cards" (56 MB on 2026-12-24) unless FILE is one.

Usage:
    python scripts/universes_beyond.py [FILE.jsonl.gz]
"""
import collections
import gzip
import json
import shutil
import sys
import tempfile
import unicodedata
import urllib.request
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
# Not cards that are in a deck.
NOT_CARDS = {"token", "double_faced_token", "emblem", "art_series", "memorabilia"}


def get(url: str):
    headers = {"User-Agent": "Crabomination/1.0", "Accept": "*/*"}
    return urllib.request.urlopen(urllib.request.Request(url, headers=headers))


def download(to: Path) -> None:
    files = json.load(get("https://api.scryfall.com/bulk-data"))["data"]
    url = next(f["jsonl_download_uri"] for f in files if f["type"] == "default_cards")
    with get(url) as body, to.open("wb") as out:
        shutil.copyfileobj(body, out)


def is_marked(printing: dict) -> bool:
    return "universesbeyond" in printing.get("promo_types", ()) or printing.get("security_stamp") == "triangle"


def is_renamed(printing: dict) -> bool:
    """Whether Arena has it in Magic's own world as another card."""
    faces = [printing, *printing.get("card_faces", ())]
    return printing["set"] == "om1" and any(face.get("printed_name") for face in faces)


def only_beyond(cards) -> set[str]:
    """The sets, of (set, is marked) pairs, with nothing else. A few cards in
    them aren't marked."""
    marked = collections.defaultdict(list)
    for code, beyond in cards:
        marked[code].append(beyond)
    return {code for code, all_of in marked.items() if sum(all_of) > 0.9 * len(all_of)}


def names(cards: set[str], split: set[str]) -> list[str]:
    """What the game may call them: by the front face, `split` ones also by
    both, and some without their accents."""
    out = cards | {name for name in split if name.split(" // ")[0] in cards}
    out |= {unicodedata.normalize("NFKD", name).encode("ascii", "ignore").decode() for name in out}
    return sorted(out)


def main() -> None:
    with tempfile.TemporaryDirectory() as folder:
        path = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(folder) / "default.jsonl.gz"
        if len(sys.argv) < 2:
            download(path)
        with gzip.open(path, "rt", encoding="utf-8") as lines:
            printings = [
                (card["name"], card["layout"], card["set"], is_marked(card))
                for card in map(json.loads, lines)
                if not {card["layout"], card["set_type"]} & NOT_CARDS and not is_renamed(card)
            ]
    split = {name for name, layout, _, _ in printings if layout == "split"}
    all_beyond = only_beyond((code, beyond) for *_, code, beyond in printings)
    print("nothing else in", *sorted(all_beyond))
    # By name: in Magic's own world, and in another.
    cards = {False: set(), True: set()}
    for name, _, code, beyond in printings:
        cards[beyond or code in all_beyond].add(name.split(" // ")[0])
    for path, listed in [("crabomination_base/src/universes_beyond.txt", cards[True] - cards[False]),
                         ("crabomination_art/src/crossover_printings.txt", cards[True] & cards[False])]:
        (REPO / path).write_text("".join(f"{name}\n" for name in names(listed, split)), encoding="utf-8")
        print(f"{len(listed)} cards in {path}")


if __name__ == "__main__":
    main()
