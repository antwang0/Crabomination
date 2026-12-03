#!/usr/bin/env python3
"""CR 603.4 — triggers whose intervening "if" is checked only on resolution.

"When/Whenever/At …, if <cond>, …" is checked twice: as the event happens (no
trigger at all when false) and again on resolution. A def that carries the
condition only as a resolution-time `Effect::If`, with no `EventSpec.filter`,
fires a trigger that should never have existed (Garruk's Uprising, Knight of
the White Orchid: a condition that turns true before resolution draws / fetches).

  cargo build -p crabomination --bin dump_cards
  target/debug/dump_cards --trigger-events > /tmp/te.tsv
  scripts/audit_intervening_if.py /tmp/te.tsv [--pod pod_names.txt]

Prints `name<TAB>triggeredI<TAB>oracle sentence` for every card whose oracle has
an intervening "if" and that has a trigger with `filter: None` whose effect is
an `If` at the top. Read the row before believing it.

`--recheck` prints the mirror class instead: a fire-time filter and no
top-level `If`, so the condition is never re-checked on resolution (Guardian
Project's 2019 ruling: a creature that died in response shares its own name).
Most rows' filters are the event's subject, not the "if" — a lead list.
"""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# An ability word ("Lieutenant — ", "Landfall — ") may precede the trigger word.
INTERVENING = re.compile(r"(?:^|\n|\. )(?:[A-Z][\w' ,-]* — )?((?:When|Whenever|At)\b[^.\n]*?, if [^.\n]*)", re.M)


def oracle_index():
    d = json.load(open(ROOT / "scripts" / ".scryfall_cache.json"))
    out = {}
    for k, v in d.items():
        if not isinstance(v, dict):
            continue
        faces = v.get("card_faces") or []
        out[k.lower()] = v.get("oracle_text") or "\n".join(f.get("oracle_text", "") for f in faces)
        for f in faces:
            out.setdefault(f["name"].lower(), f.get("oracle_text", ""))
    return out


def main():
    tsv = sys.argv[1]
    pod = None
    if "--pod" in sys.argv:
        pod = {l.strip().lower() for l in open(sys.argv[sys.argv.index("--pod") + 1]) if l.strip()}
    oracle = oracle_index()
    rows = {}
    for line in open(tsv, encoding="utf-8"):
        parts = line.rstrip("\n").split("\t")
        if len(parts) < 4:
            continue
        name, where, event, effect = parts[:4]
        rows.setdefault(name, []).append((where, event, effect))
    hits = 0
    for name, trigs in sorted(rows.items()):
        if pod is not None and name.lower() not in pod:
            continue
        text = oracle.get(name.lower(), "")
        # Reminder text never carries a card's own trigger.
        text = re.sub(r"\([^)]*\)", "", text)
        sentences = INTERVENING.findall(text)
        if not sentences:
            continue
        recheck = "--recheck" in sys.argv
        for where, event, effect in trigs:
            # The spec's own filter, not a nested one further down the Debug dump.
            own_none = re.search(r"scope: [^,]+, filter: None", event) is not None
            hit = (not own_none and not effect.startswith("If {")) if recheck else (
                own_none and effect.startswith("If {"))
            if hit:
                hits += 1
                print(f"{name}\t{where}\t{sentences[0][:140]}")
    print(f"# {hits} rows", file=sys.stderr)


if __name__ == "__main__":
    main()
