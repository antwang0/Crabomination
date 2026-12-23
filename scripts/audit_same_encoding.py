#!/usr/bin/env python3
"""Cards with one encoding must print one text.

Groups abilities by their encoded string (`dump_cards --effects`, or `--heads`
over `dump_cards --trigger-events`), names and prompts aside, and lists each
card whose printed clause differs from its group's in a word that matters
("combat", "nonland", "until", "graveyard" ..). A reading list, not a gate:
about one row in ten is a bug, the rest a condition kept elsewhere
(`condition`, `once_per_turn`) or grammar.

    cargo run -q --bin dump_cards -- --effects > effects.tsv
    python3 scripts/audit_same_encoding.py effects.tsv [--from 0] [--to 100]
    cargo run -q --bin dump_cards -- --trigger-events > events.tsv
    python3 scripts/audit_same_encoding.py --heads events.tsv
"""
import argparse
import collections
import difflib
import json
import re
from pathlib import Path

CACHE = Path(__file__).resolve().parent / ".scryfall_cache.json"
THIS = r"\bthis (creature|artifact|enchantment|land|permanent|aura|equipment|vehicle|token|spell|card|saga|planeswalker|siege|class|room|spacecraft|planet|battle)\b"
WORDS = (
    "nontoken token noncombat combat nonland land noncreature creature artifact enchantment planeswalker opponent "
    "player another random tapped untapped legendary nonlegendary attacking blocking top bottom exile graveyard hand "
    "library instead unless can't twice additional first reveal discard draw sacrifice destroy color colorless power "
    "toughness loses any mana upkeep dies leaves enters attacks blocks cast casts one"
).split() + ["until end of turn", "this turn", "mana value", "face down", "owner's", "from anywhere", "one or more", "if"]
SPLIT = [(w, re.compile(r"\b" + re.escape(w) + r"\b")) for w in WORDS]


def oracle():
    out = {}
    for v in json.loads(CACHE.read_text()).values():
        if not isinstance(v, dict):
            continue
        faces = [f.get("oracle_text", "") for f in v.get("card_faces") or [] if isinstance(f, dict)]
        text = v.get("oracle_text") or "\n".join(faces)
        out[v["name"]] = text
        out.setdefault(v["name"].split(" // ")[0], text)
    return out


def norm(text, name):
    text = re.sub(r"\([^)]*\)", "", text)
    for n in sorted({name, name.split(",")[0], name.split(" the ")[0]}, key=len, reverse=True):
        text = text.replace(n, "~")
    return re.sub(THIS, "~", text, flags=re.I).lower()


def clauses(slot, name, text, heads):
    out = []
    for line in norm(text, name).split("\n"):
        line = re.sub(r"^[a-z' ,!-]{2,40} — ", "", line.strip()).lstrip("• ").strip()
        trigger = re.match(r"((?:when|whenever|at) .*?), (.*)", line)
        if heads:
            if trigger:
                cond = re.match(r"(if [^,]*),", trigger.group(2))
                out.append(trigger.group(1) + (", " + cond.group(1) if cond else ""))
        elif slot.startswith("activated"):
            if ":" in line:
                out.append(line.split(":", 1)[1].strip())
        elif slot.startswith("triggered"):
            if trigger:
                out.append(trigger.group(2))
        elif line:
            out.append(line)
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("dump")
    ap.add_argument("--heads", action="store_true")
    ap.add_argument("--from", dest="lo", type=int, default=0)
    ap.add_argument("--to", dest="hi", type=int, default=100)
    args = ap.parse_args()
    text = oracle()
    groups = collections.defaultdict(dict)
    for line in open(args.dump):
        p = line.rstrip("\n").split("\t")
        if len(p) < 3 or p[0] not in text:
            continue
        key = re.sub(r'(description|prompt): "(?:[^"\\]|\\.)*"', "", p[2])
        found = clauses(p[1], p[0], text[p[0]], args.heads)
        if len(key) >= 24 and found:
            groups[(re.sub(r"\d+$", "", p[1]), key)].setdefault(p[0], found)
    sig = lambda t: frozenset(w for w, r in SPLIT if r.search(t))
    rows = []
    for (slot, _), cards in groups.items():
        count = collections.Counter(s for v in cards.values() for s in {sig(x) for x in v})
        if len(cards) < 2 or not count or count.most_common(1)[0][1] < 2:
            continue
        base, n = count.most_common(1)[0]
        ref = next(x for v in cards.values() for x in v if sig(x) == base)
        for name, found in cards.items():
            if base in {sig(x) for x in found}:
                continue
            own = max(found, key=lambda x: difflib.SequenceMatcher(None, ref, x).ratio())
            near = difflib.SequenceMatcher(None, ref, own).ratio()
            rows.append((near, name, slot, n, ref, own, "/".join(sorted(sig(ref) ^ sig(own)))))
    rows.sort(key=lambda r: -r[0])
    print(f"{len(rows)} rows")
    for near, name, slot, n, ref, own, diff in rows[args.lo : args.hi]:
        print(f"{name} [{slot}] {diff}\n    {n} cards: {ref[:150]}\n    printed: {own[:170]}")


if __name__ == "__main__":
    main()
