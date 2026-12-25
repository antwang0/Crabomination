#!/usr/bin/env python3
"""Library-search resolvers that skip Opposition Agent's hijack.

"You control your opponents while they're searching their libraries. While an
opponent is searching their library, they exile each card they find." Every
resolver that searches its searcher's own library (it asks the search locks —
see `audit_search_lock.py`) must also ask `search_hijacker` (the hijacker
picks; finds go through `exile_found_for_hijacker` / `move_found_card`), or
delegate to a resolver that does. The seventy-eighth pass found the hijack in
~half of them. No input:

    python3 scripts/audit_search_hijack.py [--gate]
"""

import glob
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from audit_search_lock import ALLOW as LOCK_ALLOW, ROOT, bodies  # noqa: E402

LOCKED = re.compile(r"begin_library_search|library_search_allowed")
GUARD = re.compile(r"search_hijacker|move_found_card|Effect::(?:May)?Search(UpToN|PickedBy)? *\{")
ALLOW = {
    **LOCK_ALLOW,
    "SearchOpponentLibraryForSameName": "another player's library (the hijack is of their own)",
    "SearchTheirLibraryAgainstNamedCard": "another player's library",
    "search_against_named_card": "another player's library",
}


def main():
    files = glob.glob(os.path.join(ROOT, "crabomination/src/game/effects/*.rs"))
    files.append(os.path.join(ROOT, "crabomination/src/game/mod.rs"))
    rows = []
    for path in sorted(files):
        src = open(path, encoding="utf-8").read()
        rel = os.path.relpath(path, ROOT)
        for name, start, body in bodies(src):
            if rel.endswith("effects/eval.rs") or (rel.endswith("game/mod.rs") and name != "landcycle_card"):
                continue
            if name in ALLOW or not LOCKED.search(body) or GUARD.search(body):
                continue
            rows.append(f"- {rel}:{src[:start].count(chr(10)) + 1}  {name}")
    print("\n".join(rows))
    print(f"\n{len(rows)} own-library search resolvers without Opposition Agent's hijack")
    return 1 if ("--gate" in sys.argv and rows) else 0


if __name__ == "__main__":
    sys.exit(main())
