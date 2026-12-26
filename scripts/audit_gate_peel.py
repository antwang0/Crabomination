#!/usr/bin/env python3
"""Read sites that match a static effect bare, for effects the catalog gates.

A static under `WhileYourTurn` / `WhileCondition` / `WhileCountersAtLeast` /
`WhileClassLevelAtLeast` is live only through `GameState::active_static` (or
`StaticEffect::ungated()` for a definition-only lane). A read site that
matches `sa.effect` directly never sees the gated copy: Nahiri's equip
discount, Limited Resources' land lock (2026-09-28), Dáin's attack tax,
Caduceus's combat shield and every gated permission a bot was given
(2026-12-26) were dead that way.

For each effect variant the catalog wraps, a site naming it is bad unless one
of the readers that peel appears close by. `REVIEWED` holds the sites that are
right as they are, by file, variant and how many.

    target/debug/dump_cards --grep "inner: " > /tmp/inner.tsv
    python3 scripts/audit_gate_peel.py --gate /tmp/inner.tsv
"""

import collections
import glob
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WRAPPERS = ("WhileYourTurn", "WhileNotYourTurn", "WhileCondition", "WhileCountersAtLeast", "WhileClassLevelAtLeast")
PEELS = re.compile(
    r"active_static|static_active_is|controls_static|ungated|WhileClassLevelAtLeast|\binner\b|\bpeel|has_static\(|"
    r"seat_static|let Some\(\w+\) = self\.active|\btax\b"
)
READS = re.compile(r"\.effect\b|static_abilities|live_statics")
G = "crabomination/src/game/"
REVIEWED = {
    # An emblem's statics have no gate.
    (G + "actions.rs", "CastFromGraveyardMatching"): 1,
    (G + "actions.rs", "CostReduction"): 1,
    (G + "actions.rs", "MayPlayLandsFromGraveyard"): 1,
    (G + "effects/mod.rs", "GrantKeyword"): 2,
    (G + "effects/mod.rs", "PumpPT"): 2,
    ("crabomination/src/server/bot.rs", "CastFromGraveyardMatching"): 1,
    # The debug assert in front of a read that peels.
    (G + "combat.rs", "AttackTaxToController"): 1,
    (G + "combat.rs", "CreaturesCantAttackController"): 1,
    # Asks for one shape (a chosen permanent, a times-attacked count, a crew, saddle or
    # bloodthirst grant, a commander's offer) no gated card has.
    (G + "combat.rs", "PumpSelfByValue"): 1,
    (G + "effects/life_loss_grants.rs", "GrantActivatedAbility"): 1,
    (G + "granted_entry.rs", "GrantKeyword"): 1,
    ("crabomination/src/server/accept_offer.rs", "GrantTriggeredAbility"): 1,
    # Crew, saddle, and what a card cares about.
    ("crabomination/src/server/bot.rs", "GrantKeyword"): 3,
    ("crabomination/src/server/bot.rs", "PumpPT"): 1,
    ("crabomination/src/sideboard.rs", "PreventUntap"): 1,
}


def main():
    args = [a for a in sys.argv[1:] if a != "--gate"]
    if not args:
        sys.exit(__doc__)
    by = {}
    for line in open(args[0]):
        name, dbg = line.split("\t", 1)
        for m in re.finditer(r"(?:%s) \{" % "|".join(WRAPPERS), dbg):
            mm = re.search(r"inner: ([A-Z][A-Za-z]*)", dbg[m.end():m.end() + 3000])
            if mm and mm.group(1) not in WRAPPERS:
                by.setdefault(mm.group(1), set()).add(name)
    found = collections.defaultdict(list)
    for f in glob.glob(os.path.join(ROOT, "crabomination/src/**/*.rs"), recursive=True):
        rel = os.path.relpath(f, ROOT)
        text = open(f).read()
        # What a test module builds is a definition, not a read.
        cut = text.find("\n#[cfg(test)]\nmod ")
        lines = (text if cut < 0 else text[:cut]).split("\n")
        for i, l in enumerate(lines):
            if l.strip().startswith("//"):
                continue
            for v in re.findall(r"(?:StaticEffect|SE)::(\w+)", l):
                if v not in by:
                    continue
                ctx = "\n".join(x for x in lines[max(0, i - 9):i + 4] if not x.strip().startswith("//"))
                if READS.search(ctx) and not PEELS.search(ctx):
                    found[(rel, v)].append(i + 1)
    bad = 0
    for (rel, v), at in sorted(found.items()):
        if len(at) > REVIEWED.get((rel, v), 0):
            bad += 1
            print(f"{v:36} {', '.join(sorted(by[v])[:3]):60} {rel}:{','.join(map(str, at))}")
    print(f"{bad} rows")
    if "--gate" in sys.argv and bad:
        sys.exit(1)


main()
