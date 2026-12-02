#!/usr/bin/env python3
"""Printed "+N/+M" / "-N/-M" pumps vs the definition's P/T deltas (exploratory).

A row names a card whose oracle prints a fixed P/T change no pair in the
definition carries: `PumpPT` (`power: Const(N), toughness: Const(M)` or bare
ints), equip / aura bonuses, anthem statics. Quoted (granted) text, X / "for
each" pumps and the "+1/+1 counter" noun are skipped; a row is a lead.

    target/debug/dump_cards --grep "" > /tmp/all.tsv   # --pod NAMES: dump_cards --pod
    python3 scripts/audit_pump_amounts.py /tmp/all.tsv [--pod NAMES]
"""

import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from audit_counter_kinds import CACHE, oracle_of  # noqa: E402

PRINTED = re.compile(r"(?<![\w/])([+-])(\d+)/([+-])(\d+)(?!\d)")
PAIR = re.compile(r"power: (?:Const\()?(-?\d+)\)?, toughness: (?:Const\()?(-?\d+)\)?|\((-?\d+), (-?\d+)\)")


def main():
    cache = json.load(open(CACHE, encoding="utf-8"))
    pod = None
    if "--pod" in sys.argv:
        pod = {ln.strip() for ln in open(sys.argv[sys.argv.index("--pod") + 1], encoding="utf-8")}
    out = []
    for line in open(sys.argv[1], encoding="utf-8"):
        if "\t" not in line:
            continue
        name, dbg = line.rstrip("\n").split("\t", 1)
        card = cache.get(name)
        if not isinstance(card, dict) or (pod is not None and name not in pod):
            continue
        text = re.sub(r"[\"“][^\"”]*[\"”]", "", oracle_of(card))
        pairs = set()
        for m in PAIR.finditer(dbg):
            a, b = (m.group(1), m.group(2)) if m.group(1) is not None else (m.group(3), m.group(4))
            pairs.add((int(a), int(b)))
        for m in PRINTED.finditer(text):
            sentence = re.split(r"[.\n]", text[m.end():], maxsplit=1)[0]
            if re.match(r"\s*counters?\b", sentence) or re.search(r"for each|for every|, where X", sentence):
                continue
            p = int(m.group(2)) * (1 if m.group(1) == "+" else -1)
            t = int(m.group(4)) * (1 if m.group(3) == "+" else -1)
            if (p, t) not in pairs:
                out.append(f"{name}\t{m.group(0)}\t{text[max(0, m.start() - 50):m.end() + 30].strip()!r}")
    print("\n".join(sorted(set(out))))
    print(f"# {len(set(out))} rows", file=sys.stderr)


if __name__ == "__main__":
    main()
