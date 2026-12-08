#!/usr/bin/env python3
"""Census: a MANDATORY "[cost]. If you do, [payoff]" (no "you may") whose
definition runs the payoff even when the cost did nothing.

CR 608.2c — "if you do" asks whether the earlier instruction was carried out.
A forced "Sacrifice a creature. If you do, search …" with no creature to
sacrifice must not search. The engine's `may_cost.rs` gates the optional
form; this lists the mandatory one so each row can be read against its
definition.

    python3 scripts/audit_forced_if_you_do.py           # rows to read
    python3 scripts/audit_forced_if_you_do.py --count

A row is a candidate, not a finding: the reader checks whether the cost step
gates the payoff (a dedicated `…Then` / `…If` variant, an `If` on a
predicate, a filter on what was moved). Reads `scripts/.scryfall_cache.json`.
"""

import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from audit_dropped_may import CACHE, CATALOG, ROOT, defs_in  # noqa: E402

COST_VERBS = ("sacrifice", "discard", "exile", "remove", "pay", "return", "tap", "put")
# The cost sentence: the clause right before ". If you do" / "; if you do".
SENT = re.compile(r"([^.;\n]*)[.;] if you do\b")


def main():
    cache = json.load(open(CACHE, encoding="utf-8"))
    lower = {k.lower(): v for k, v in cache.items() if isinstance(v, dict)}
    for k, v in list(cache.items()):
        if isinstance(v, dict):
            lower.setdefault(k.split(" // ")[0].lower(), v)
    rows, seen = [], set()
    for dirpath, _, files in os.walk(CATALOG):
        for f in sorted(files):
            if not f.endswith(".rs"):
                continue
            for fn, name, body, path in defs_in(os.path.join(dirpath, f)):
                card = lower.get(name.lower())
                if card is None or name in seen:
                    continue
                text = card.get("oracle_text") or " ".join(
                    fc.get("oracle_text", "") for fc in card.get("card_faces", [])
                )
                oracle = re.sub(r"\([^)]*\)", " ", text).lower()
                for m in SENT.finditer(oracle):
                    clause = m.group(1).strip()
                    # The last sentence-like segment: after a colon or comma lead-in.
                    tail = re.split(r":|, (?=(?:" + "|".join(COST_VERBS) + r")\b)", clause)[-1].strip()
                    if "may" in clause or not tail.startswith(COST_VERBS):
                        continue
                    seen.add(name)
                    rows.append((os.path.relpath(path, ROOT), fn, name, tail[:90]))
                    break
    rows.sort()
    if "--count" not in sys.argv:
        for path, fn, name, tail in rows:
            print(f"{path}::{fn}\n    {name}: “{tail}. if you do”")
    print(f"# {len(rows)} mandatory '[cost]. If you do' definitions")


if __name__ == "__main__":
    main()
