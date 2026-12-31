#!/usr/bin/env python3
"""Library-search resolvers that skip the search locks (CR 101.2 / 701.23).

Stranglehold / Ashiok, Dream Render (`OpponentsCantSearchLibraries`), the
`PreventSearchesThisTurn` turn lock and Leonin Arbiter's tax bind every search
of a player's own library. The seventy-seventh pass found the lock in 7 of ~20
`Search*` resolvers (landcycling had none); each now asks
`begin_library_search` (locks + tax + the search event) or
`library_search_allowed`, or delegates to `Effect::Search` / `SearchUpToN` /
`SearchPickedBy`, which ask it themselves. A search of another player's
library asks `library_search_allowed_by(searcher, owner)` (Stranglehold binds
it, Ashiok doesn't — seventy-eighth).

Scope: every `Effect::<..Search..>` arm and `fn search_*` helper under
`crabomination/src/game/effects/`, plus `landcycle_card` (`eval.rs` only reads values). A resolver that
searches another player's library, or not a library at all, is allowlisted
below with its reason. No input:

    python3 scripts/audit_search_lock.py [--gate]
"""

import glob
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GUARD = re.compile(r"begin_library_search|library_search_allowed(_by)?|Effect::(?:May)?Search(UpToN|PickedBy)? *\{")
ALLOW = {
    "SearchSameNameToBattlefield": "delegates to search_same_name_to_battlefield",
    "SearchTheCityReturn": "searches an exile pile, not a library",
    "SearchTheirLibraryAgainstNamedCard": "delegates to search_against_named_card",
    "PreventSearchesThisTurn": "the lock itself",
    "SearchAuraAttachToSource": "delegates to search_aura_attach_to_source",
    "SearchExileThenTokensPerCard": "delegates to search_exile_then_tokens",
    "SearchRevealPunishSameNameCasters": "delegates to search_reveal_punish_same_name",
    "SearchDistinctPowersOpponentReturnsTwo": "delegates to search_distinct_powers_opponent_returns_two",
    "SearchAttachToPlayer": "delegates to search_attach_to_player",
    "SearchCombine": "delegates to search_combine (game/augment.rs)",
    "OneSearch": "a selector arm, not a resolver",
}
ARM = re.compile(r"^( {12})(?:e @ \()?Effect::(\w*Search\w*)\b[^\n]*(?:=>|\{|\|)", re.M)
ARM_END = re.compile(r"^ {12}(?:Effect::|e @|_ =>|\}$)", re.M)
FN = re.compile(r"^( +)(?:pub(?:\([a-z]+\))? )?fn (search_\w+|landcycle_card)\b", re.M)


def bodies(src):
    for m in ARM.finditer(src):
        end = ARM_END.search(src, m.end())
        yield m.group(2), m.start(), src[m.start() : end.start() if end else len(src)]
    for m in FN.finditer(src):
        close = re.compile(r"^" + m.group(1) + r"\}$", re.M).search(src, m.end())
        yield m.group(2), m.start(), src[m.start() : close.end() if close else len(src)]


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
            if name in ALLOW or GUARD.search(body):
                continue
            rows.append(f"- {rel}:{src[:start].count(chr(10)) + 1}  {name}")
    print("\n".join(rows))
    print(f"\n{len(rows)} library-search resolvers without the search locks")
    return 1 if ("--gate" in sys.argv and rows) else 0


if __name__ == "__main__":
    sys.exit(main())
