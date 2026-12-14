#!/usr/bin/env python3
"""CR 601.2c — every cast path asks the one spell target gate.

`check_target_legality*` can't see the spell's colour or type, so a cast body
that asks it directly skips protection / hexproof from a quality (CR 702.16b /
702.11e): a flashback Firebolt at a pro-red creature, Snuff Out's alternative
cost at a pro-black one (the hundred-fourth Commander run). A `fn cast_*` body
in `crabomination/src/game` must ask `spell_targets_legal` /
`spell_target_legal` (`game/spell_target_gate.rs`) instead.

    python3 scripts/audit_spell_target_gate.py [--gate]
"""

import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FN = re.compile(r"^\s*(?:pub(?:\([\w:]+\))? )?fn (\w+)")
CALL = re.compile(r"\bcheck_target_legality(?:_with_source)?\(")


def main():
    hits = []
    for dirpath, _, files in os.walk(os.path.join(ROOT, "crabomination", "src", "game")):
        for name in sorted(files):
            if not name.endswith(".rs"):
                continue
            path = os.path.join(dirpath, name)
            current = None
            for n, line in enumerate(open(path, encoding="utf-8"), 1):
                m = FN.match(line)
                if m:
                    current = m.group(1)
                if current and current.startswith("cast_") and CALL.search(line):
                    hits.append(f"{os.path.relpath(path, ROOT)}:{n} {current}: {line.strip()[:80]}")
    for h in hits:
        print(h)
    print(f"{len(hits)} cast body(ies) asking check_target_legality directly")
    if "--gate" in sys.argv and hits:
        sys.exit(1)


if __name__ == "__main__":
    main()
