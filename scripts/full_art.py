#!/usr/bin/env python3
"""Which printing of each card to show for its art: the full art ones.

Writes `crabomination_art/src/full_art.txt`, a line a card: its name, the
printing's id on Scryfall, and `2` if it has two sides with a picture each. A
card that isn't there has no such printing and looks as usual.

The best first (`style`): a picture to the edges in the frame that most cards
have, a set's own frame, Secret Lair's, a picture to the left and right edges,
and one with its text over the picture. Left out are those that can't be read
at a table or aren't the card's own picture: without text, film posters, a
joke set, frames around a small picture, numbered copies, and Universes Beyond
for a card that Magic has in its own world.

Run it when a new set is out. It downloads Scryfall's "default cards" (56 MB
on 2026-12-24) unless FILE is one.

Usage:
    python scripts/full_art.py [FILE.jsonl.gz]
"""
import collections
import gzip
import json
import re
import sys
import tempfile
import unicodedata
from pathlib import Path

from universes_beyond import NOT_CARDS, REPO, download, is_marked, only_beyond

SECRET_LAIR = {"sld", "slp", "slc", "slu"}
# Whole sets of frames: Amonkhet's gold ones, Thunder Junction's newspaper,
# and Secret Lair's joke printings.
UNREADABLE = {"mp2", "otp", "slz"}
# Only their special frames: "wanted" posters, and dark ones that glow.
UNREADABLE_SPECIAL = {"otj", "dsk"}
# For a few buyers: a number, or a foil that the scan shows as a haze.
COLLECTOR = {
    "serialized", "doublerainbow", "surgefoil", "fracturefoil", "rainbowfoil", "galaxyfoil", "halofoil", "raisedfoil",
    "textured", "neonink", "oilslick", "facetfoil", "firstplacefoil", "headliner", "ripplefoil",
}


def style(card: dict) -> int | None:
    """How good the printing is as full art, 0 the best; None if it isn't."""
    effects, promo = set(card.get("frame_effects", ())), set(card.get("promo_types", ()))
    full, borderless = card["full_art"], card["border_color"] == "borderless"
    special, code = "showcase" in effects, card["set"]
    if (
        card["textless"] or card["digital"] or card["oversized"] or card.get("flavor_name") or card["lang"] != "en"
        or card["image_status"] in ("missing", "placeholder") or card["border_color"] == "gold" or "poster" in promo
        or code in UNREADABLE or (special and code in UNREADABLE_SPECIAL)
    ):
        return None
    if code in SECRET_LAIR and (full or special):
        return None
    if full and special:
        return 4
    if full or borderless:
        return 1 if special else 2 if code in SECRET_LAIR else 0
    return 3 if "extendedart" in effects else None


def order(card: dict) -> tuple:
    """The least is the printing to show, of those with a style."""
    fancy = bool(COLLECTOR & set(card.get("promo_types", ()))) or "nonfoil" not in card["finishes"]
    year, month, day = map(int, card["released_at"].split("-"))
    number = int(re.sub(r"\D", "", card["collector_number"]) or 0)
    return (style(card), card["image_status"] != "highres_scan", fancy, card["full_art"] and "inverted" in card.get("frame_effects", ()),
            card["promo"], -year, -month, -day, number)


def plain(name: str) -> str:
    """As the game may call it: without its accents."""
    return unicodedata.normalize("NFKD", name).encode("ascii", "ignore").decode()


def main() -> None:
    with tempfile.TemporaryDirectory() as folder:
        path = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(folder) / "default.jsonl.gz"
        if len(sys.argv) < 2:
            download(path)
        with gzip.open(path, "rt", encoding="utf-8") as lines:
            printings = [card for card in map(json.loads, lines) if not {card["layout"], card["set_type"]} & NOT_CARDS]
    elsewhere = only_beyond((card["set"], is_marked(card)) for card in printings)
    of = collections.defaultdict(list)
    for card in printings:
        of[card["name"]].append(card)
    shown = {}
    for name, cards in of.items():
        own = [card for card in cards if not is_marked(card) and card["set"] not in elsewhere]
        shown[name] = min((card for card in own or cards if style(card) is not None), key=order, default=None)
    # By the whole name, by its front, and by another part that has no picture
    # of its own (an adventure). Not by one that is another card's name.
    lines = {}
    for part in range(3):
        for name, card in shown.items():
            faces = card.get("card_faces", []) if card else []
            sides = sum("image_uris" in face for face in faces)
            called = [[name], [name.split(" // ")[0]], [face["name"] for face in faces[1:]] if not sides else []][part]
            for alias in called:
                if card and (part == 0 or alias not in shown):
                    line = "\t".join([card["id"]] + ["2"] * (sides == 2))
                    lines.setdefault(alias, line)
                    lines.setdefault(plain(alias), line)
    out = "crabomination_art/src/full_art.txt"
    (REPO / out).write_text("".join(f"{name}\t{line}\n" for name, line in sorted(lines.items())), encoding="utf-8")
    styles = collections.Counter(style(card) for card in shown.values() if card)
    print(f"{sum(styles.values())} of {len(shown)} cards in {out}, by style {dict(sorted(styles.items()))}")


if __name__ == "__main__":
    main()
