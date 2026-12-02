#!/usr/bin/env python3
"""Printed static paragraphs vs the definition's top-level static count.

`audit_missing_static.py` reports a permanent with a static paragraph and no
carrier at all; this one counts: a card printing two static paragraphs whose
definition holds one `StaticAbility` may have dropped the other (exploratory;
CR 604.1). Paragraphs carried by a dedicated field (cost reductions, "can't
block", "enters tapped", Aura / Equipment bonuses) read as false positives —
`REVIEWED` lists the ones read and found carried.

    target/debug/dump_cards --shape > /tmp/shape.tsv
    target/debug/dump_cards --pod > /tmp/pod.txt
    python3 scripts/audit_static_deficit.py /tmp/shape.tsv [--pod /tmp/pod.txt]
"""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from audit_counter_kinds import CACHE, oracle_of  # noqa: E402
from audit_missing_static import ACTIVATED, NOT_STATIC, PERMANENT, TRIGGER  # noqa: E402

REVIEWED: set[str] = set()


def static_paragraphs(card, name):
    kws = {k.lower() for k in card.get("keywords") or []}
    out = []
    for para in oracle_of(card).replace(name, "~").split("\n"):
        para = para.strip()
        if not para or TRIGGER.search(para) or ACTIVATED.search(para) or NOT_STATIC.search(para):
            continue
        first = para.split(",")[0].split(" ")[0].lower()
        if any(para.lower().startswith(k) for k in kws) or first in kws:
            continue
        out.append(para)
    return out


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    cache = json.load(open(CACHE, encoding="utf-8"))
    pod = None
    if "--pod" in sys.argv:
        pod = {ln.strip() for ln in open(sys.argv[sys.argv.index("--pod") + 1], encoding="utf-8")}
    rows = []
    for line in open(args[0], encoding="utf-8"):
        name, statics, *_ = line.rstrip("\n").split("\t")
        card = cache.get(name)
        if not isinstance(card, dict) or name in REVIEWED or (pod is not None and name not in pod):
            continue
        if card.get("card_faces") or not PERMANENT.search(card.get("type_line", "")):
            continue
        paras = static_paragraphs(card, name)
        if len(paras) > int(statics):
            rows.append(f"{name}\t{statics}/{len(paras)}\t" + " | ".join(p[:90] for p in paras))
    print("\n".join(sorted(rows)))
    print(f"# {len(rows)} rows", file=sys.stderr)


if __name__ == "__main__":
    main()
