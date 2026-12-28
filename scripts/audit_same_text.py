#!/usr/bin/env python3
"""Cards that print the same abilities must do the same things.

The converse of `audit_same_encoding.py`: groups cards by their oracle text
(own name, reminder text and evergreen keywords aside) and by card kind, and
lists each whose behaviour on `meta_sweep`'s board isn't its group's.

    cargo build -p crabomination --example meta_sweep
    target/debug/examples/meta_sweep deeds > deeds.tsv
    python3 -I scripts/audit_same_text.py deeds.tsv ORACLE.jsonl.gz [--numbers]

`--numbers` reads every number as one, and compares only which events do
anything. A reading list, not a gate.
"""
import collections
import gzip
import json
import re
import sys

EVERGREEN = ("flying reach menace haste vigilance|first strike|double strike|trample deathtouch lifelink defender "
             "flash indestructible hexproof shroud fear intimidate shadow").replace(" strike", "_strike").replace("|", " ").split()
EVERGREEN = {k.replace("_", " ") for k in EVERGREEN}
THIS = r"\bthis (creature|artifact|enchantment|land|permanent|aura|equipment|vehicle|spell|card)\b"


def lines(text, name):
    text = re.sub(r"\([^)]*\)", "", text)
    for n in sorted({name, name.split(",")[0], name.split(" the ")[0]}, key=len, reverse=True):
        text = text.replace(n, "~")
    out = []
    for line in re.sub(THIS, "~", text, flags=re.I).lower().split("\n"):
        line = line.strip()
        if line and not all(k.strip() in EVERGREEN for k in re.split("[,;]", line)):
            out.append(line)
    return tuple(sorted(out))


def only(this, that):
    """What `this` did that `that` didn't."""
    if not isinstance(this, str) or not isinstance(that, str):
        return this
    theirs = that.split(" ; ")
    return " ; ".join(x for x in this.split(" ; ") if x not in theirs)


def main():
    numbers = "--numbers" in sys.argv
    deeds, table = [a for a in sys.argv[1:] if not a.startswith("--")]
    did = collections.defaultdict(dict)
    for row in open(deeds):
        cols = row.rstrip("\n").split("\t")
        if len(cols) == 3:
            did[cols[0]][cols[1]] = cols[2]
    groups = collections.defaultdict(list)
    for row in gzip.open(table, "rt"):
        c = json.loads(row)
        if c.get("card_faces") or c["name"] not in did:
            continue
        text = lines(c.get("oracle_text") or "", c["name"])
        if not text:
            continue
        kind = tuple(k for k in ("Creature", "Aura", "Equipment", "Land", "Artifact", "Enchantment", "Instant", "Sorcery") if k in c["type_line"])
        if numbers:
            text = tuple(re.sub(r"\b(\d+|one|two|three|four|five|six|an?)\b", "#", t) for t in text)
        groups[kind[:1] if "Creature" in kind else kind, text].append(c["name"])
    for (_, text), names in sorted(groups.items(), key=lambda g: -len(g[1])):
        if len(names) < 2:
            continue
        seen = collections.defaultdict(list)
        for n in names:
            d = did[n]
            seen[tuple(sorted((e, v == "nothing") for e, v in d.items())) if numbers else tuple(sorted(d.items()))].append(n)
        if len(seen) < 2:
            continue
        most = max(seen, key=lambda k: len(seen[k]))
        print("##", " / ".join(text)[:300], f"[{len(names)}: {', '.join(seen[most][:3])}]")
        for k, who in seen.items():
            if k == most:
                continue
            a, b = dict(most), dict(k)
            gap = [f"{e}: {only(a.get(e), b.get(e))} | {only(b.get(e), a.get(e))}" for e in sorted({*a, *b}) if a.get(e) != b.get(e)]
            print("  ", ", ".join(who[:6]), "::", " ;; ".join(gap)[:420])


main()
