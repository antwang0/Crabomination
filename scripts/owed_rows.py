#!/usr/bin/env python3
"""What `meta_sweep owed` saw paid, against what each card prints before its colons (CR 602.2b).

    meta_sweep owed > rows.tsv; python3 scripts/owed_rows.py rows.tsv

A row pays something no cost of the card names (an effect done too early), or never pays what one names (a cost done too late).
"""
import collections
import json
import re
import sys
from pathlib import Path

CACHE = Path(__file__).resolve().parent / ".scryfall_cache.json"
# What was seen, and the words of a cost that may do it.
PAYS = {
    "this to exile": r"exile|craft|scaveng|embalm|eternaliz|encore",
    "this to graveyard": r"sacrifice|transfigure|discard|loyalty|blood",
    "this to hand": r"return|ninjutsu",
    "others tapped": r"\btap|station|crew|saddle|waterbend|convoke|improvise",
    "tapped": r"\{T\}|\btap\b|outlast|station|saddle|crew",
    "counters": r"counter|loyalty|\{E\}",
    "life": r"life",
    "play to exile": r"exile|craft",
    "play to graveyard": r"sacrifice|offering|blight|damage",
    "play to hand": r"return",
    "hand to graveyard": r"discard|reinforce|cycl|specialize",
    "hand to exile": r"exile",
    "graveyard to exile": r"exile|craft|evidence|delve",
    "this to library": r"library",
    "play to library": r"library",
    "hand to library": r"library",
    "graveyard to library": r"library|bottom",
    "graveyard to hand": r"return|hand",
    "graveyard to play": r"$^",
    "hand to play": r"$^",
}
# And the cost that must be seen, if any ability of the card went on the stack.
OWES = {
    r"\btap (an|another|two|three|four|x|\w+) (other )?untapped": "others tapped",
    r"\bsacrifice (this|~)": "this to graveyard",
    r"\bexile (this (?!card)|~)": "this to exile",
    r"\breturn (this|~)[^,]* hand": "this to hand",
    r"\bpay \d+ life": "life",
    r"\bdiscard (a|two|your|an) ": "hand to graveyard",
}


def main():
    text = {}
    for c in json.load(open(CACHE, encoding="utf-8")).values():
        if isinstance(c, dict):
            f = (c.get("card_faces") or [c])[0]
            text[f.get("name") or c["name"]] = f.get("oracle_text") or ""
    seen = collections.defaultdict(dict)
    for line in open(sys.argv[1], encoding="utf-8"):
        name, ev, row = line.rstrip("\n").split("\t", 2)
        seen[name][ev] = row.split(" ; ")
    n = 0
    for name, evs in seen.items():
        if name not in text:
            continue
        said = re.sub(r'"[^"]*"', "", text[name]).replace(name, "~").replace(name.split(",")[0], "~")
        lines = [l for l in said.split("\n")]
        costs = [l.split(":")[0].split("—")[-1] for l in lines if ":" in re.sub(r"\([^)]*\)", "", l)]
        keyed = " / ".join(l for l in lines if ":" not in re.sub(r"\([^)]*\)", "", l))
        named = " / ".join(costs) + " / " + keyed
        why = []
        if (cast := evs.pop("self", None)) is not None:
            extra = " ".join(re.findall(r"additional cost to cast[^.]*\.", said, re.I))
            kinds = {re.sub(r" -?\d+$", "", p) for p in cast}
            for kind in kinds - {"mana"}:
                if not re.search(PAYS[kind], extra + keyed, re.I):
                    why.append(f"cast paid '{kind}'")
            if extra and " or " not in extra and kinds == {"mana"} and not re.search(r"you may|choose|reveal|behold", extra, re.I):
                why.append("cast paid nothing more")
        for ev, paid in evs.items():
            for p in paid:
                kind = re.sub(r" -?\d+$", "", p)
                if kind != "mana" and not re.search(PAYS[kind], named, re.I):
                    why.append(f"{ev} paid '{p}'")
        taps = [c for c in costs if "{T}" in c]
        if len(taps) == len(costs) and costs and not all("tapped" in p or any(x.startswith("this to") for x in p) for p in evs.values()):
            why.append("not tapped")
        kinds = {re.sub(r" -?\d+$", "", p) for paid in evs.values() for p in paid}
        # Every ability of the card was seen: what they name is there somewhere.
        if len(evs) >= min(3, len(costs)):
            for rx, kind in OWES.items():
                if re.search(rx, " / ".join(costs), re.I) and kind not in kinds and "graveyard" not in " ".join(costs):
                    why.append(f"never '{kind}'")
        if why:
            n += 1
            print(f"{name}: {'; '.join(why)}\n    {' / '.join(lines)[:500]}\n    {dict(evs)}")
    print(f"{n} of {len(seen)} cards")


if __name__ == "__main__":
    main()
