#!/usr/bin/env python3
"""Printed "equal to <its> power / toughness" vs the definition's P/T reads
(exploratory). A row names a card whose oracle reads one stat as an amount
("damage equal to its toughness", "life equal to that creature's power")
while the definition reads no Value of that stat — usually the other stat
was encoded (power for toughness is the common slip).

    target/debug/dump_cards --grep "" > /tmp/all.tsv   # --pod NAMES: dump_cards --pod
    python3 scripts/audit_pt_values.py /tmp/all.tsv [--pod NAMES]
"""

import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from audit_counter_kinds import CACHE, oracle_of  # noqa: E402

# "equal to <owner phrase> power" / "... toughness"; "total power", "greatest
# power", "power and toughness" are separate shapes handled by the excludes.
PRINTED = re.compile(
    r"\b(?:equal to|X is) [^.;]{0,60}?\b(power|toughness)\b(?! and toughness)(?! or toughness)", re.I
)
BOTH = re.compile(r"\bpower (?:and|or) toughness\b|\bpower plus (?:its )?toughness\b", re.I)
STAT_READ = {
    "power": re.compile(r"Power(?!AtMost|AtLeast|Above|Below|Up\b|LessThan|GreaterThan)"),
    "toughness": re.compile(r"Toughness(?!AtMost|AtLeast|Above|Below|LessThan|GreaterThan)"),
}


def main():
    cache = json.load(open(CACHE, encoding="utf-8"))
    pod = None
    if "--pod" in sys.argv:
        pod = {ln.strip() for ln in open(sys.argv[sys.argv.index("--pod") + 1], encoding="utf-8")}
    bodies = {}
    for line in open(sys.argv[1], encoding="utf-8"):
        if "\t" not in line:
            continue
        name, dbg = line.rstrip("\n").split("\t", 1)
        bodies.setdefault(name, []).append(dbg)
    out = []
    for name, dbgs in bodies.items():
        card = cache.get(name)
        if not isinstance(card, dict) or (pod is not None and name not in pod):
            continue
        text = re.sub(r"[\"“][^\"”]*[\"”]", "", oracle_of(card))
        body = "\n".join(dbgs)
        # The P/T of the card itself appears as `power: N` fields; drop them.
        body = re.sub(r"\b(power|toughness): -?\d+", "", body)
        for m in PRINTED.finditer(text):
            stat = m.group(1).lower()
            if BOTH.search(m.group(0)):
                continue
            if not STAT_READ[stat].search(body):
                other = "toughness" if stat == "power" else "power"
                has_other = bool(STAT_READ[other].search(body))
                out.append(f"{stat}{'/other' if has_other else ''}\t{name}\t{m.group(0)[:90]}")
    print("\n".join(sorted(set(out))))
    print(f"# {len(set(out))} rows", file=sys.stderr)


if __name__ == "__main__":
    main()
