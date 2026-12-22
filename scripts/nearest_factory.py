#!/usr/bin/env python3
"""For each card named, the shipped card whose oracle line reads most like each
of its lines, and that card's factory — the shape to copy before writing one.

    python3 scripts/nearest_factory.py "Heretic's Punishment" "Wild Swing"

Oracle text is `.scryfall_cache.json`'s. A line's match is scored on words and
word pairs, rare ones counting for more; below ~0.5 the engine may have no such
shape yet. Each factory is printed once, trimmed.
"""
import collections
import glob
import json
import math
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FACTORY = re.compile(r"^pub fn (\w+)\(\) -> CardDefinition \{.*?^\}", re.S | re.M)
NOISE = re.compile(r"\n\s*(name|cost|power|toughness|card_types|supertypes|\.\.Default::default\(\)).*")


def key(name):
    return re.sub(r"[^a-z0-9]", "", name.lower())


def factories():
    out = {}
    for path in glob.glob(f"{ROOT}/crabomination_catalog/src/sets/**/*.rs", recursive=True):
        with open(path) as f:
            for m in FACTORY.finditer(f.read()):
                out.setdefault(key(m.group(1)), (os.path.relpath(path, ROOT), m.group(0)))
    return out


def lines(card):
    """The card's rules lines, self-references as "this", no reminder text."""
    faces = [card] if card.get("oracle_text") else card.get("card_faces") or [card]
    out = []
    for face in faces:
        text = re.sub(r" ?\([^)]*\)", "", face.get("oracle_text") or "")
        text = text.replace(face["name"], "this").replace(face["name"].split(",")[0], "this").lower()
        text = re.sub(r"this (creature|enchantment|artifact|land|card|spell|aura|equipment)", "this", text)
        out += [line for line in text.split("\n") if len(line) > 14]
    return out


def tokens(line):
    words = re.findall(r"[a-z0-9+\-/{}']+", line)
    return set(words) | set(zip(words, words[1:]))


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    with open(f"{ROOT}/scripts/.scryfall_cache.json") as f:
        cards = {n.split(" // ")[0]: c for n, c in json.load(f).items() if isinstance(c, dict) and "name" in c}
    shipped = factories()
    index, seen_in = [], collections.Counter()
    for name, card in cards.items():
        if key(name) in shipped:
            for line in lines(card):
                t = tokens(line)
                index.append((name, line, t))
                seen_in.update(t)

    def weight(ts):
        return sum(math.log(len(index) / (1 + seen_in[t])) + 0.1 for t in ts)

    printed = set()
    for want in sys.argv[1:]:
        card = cards.get(want.split(" // ")[0])
        if card is None:
            print(f"\n##### {want}: not in the oracle cache")
            continue
        print(f"\n##### {want}  {card.get('mana_cost', '')}  {card['type_line']}")
        for line in lines(card):
            t = tokens(line)
            own = weight(t)
            score, name, text = max(
                (2 * weight(t & u) / (own + weight(u)), n, k) for n, k, u in index if n != want and t & u
            )
            print(f"  * {line}\n    {score:.2f} {name}: {text[:200]}")
            if name not in printed:
                printed.add(name)
                path, source = shipped[key(name)]
                print(f"      {path}: {re.sub(r'\s+', ' ', NOISE.sub('', source))[:700]}")


if __name__ == "__main__":
    main()
