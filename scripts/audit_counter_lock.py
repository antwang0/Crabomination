#!/usr/bin/env python3
"""Every counter put on a BATTLEFIELD permanent asks the per-object lock (CR
122.1 / 614.17: Solemnity on artifacts, creatures, enchantments and lands;
Melira's Keepers; Suncleanser) — `scaled_counter_count_on` / `place_counters`
answer 0 for a locked one, or the site asks `counters_locked_on` itself. The
ninety-seventh found Solemnity read as "no counters anywhere" (planeswalkers,
battles and exiled cards locked too) and keyword counters never asking.

A write is `.add_counters(` / `keyword_counters.add(` under
`crabomination/src/game`; one of the guards must appear within WINDOW lines
above it. REVIEWED rows put counters on a card off the battlefield (exile,
the stack, a library) or keep counters already there.

    python3 scripts/audit_counter_lock.py [--gate]
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GAME = os.path.join(ROOT, "crabomination", "src", "game")
WRITE = re.compile(r"\.add_counters\(|keyword_counters\.add\(")
GUARD = re.compile(r"scaled_counter_count|counters_locked_on|place_counters|solemnity_locks")
WINDOW = 40
# (file, a fragment of the write's line or the three above): off-battlefield or a keep.
REVIEWED = [
    ("casualty_copy.rs", "Loyalty, power"),            # a planeswalker copy's starting loyalty
    ("actions.rs", "Time, n"),                         # suspend: exiled from hand
    ("stack.rs", "add_counters(kind, 1)"),             # Rayami's blood counter, in exile
    ("stack.rs", "add_counters(kind, n)"),             # the same block's exiled card
    ("stack.rs", "CounterType::Void, 1"),              # a Void-redirected graveyard arrival, in exile
    ("effects/timey_wimey.rs", "Time, mv"),            # exiled
    ("effects/time_travel.rs", "Time,"),               # suspended cards, in exile
    ("effects/mod.rs", "fuse.counter, fuse.count"),    # exiled self
    ("effects/mod.rs", "CounterType::Stun, n"),        # stun counters staying put on a host
    ("exiled_ticks.rs", "CounterType::Delay, n"),       # a spell lifted off the stack into exile
    ("effects/mod.rs", "add_counters(kind, n)"),       # the noted counters on an exiled host
    ("effects/mod.rs", "CounterType::Time, *n"),       # a countered spell exiled suspended
    ("effects/mod.rs", "add_counters(*kind, 1)"),      # revealed cards exiled with a counter
    ("effects/mod.rs", "add_counters(*counter, 1)"),   # an exiled top card
    ("effects/hatching.rs", "add_counters(kind, 1)"),  # a library card
    ("effects/voyage.rs", "Voyage, 1"),                # the voyaging card, in exile
    ("effects/mod.rs", "add_counters(*kind, base)"),   # `AddCounter` on a card in exile
    ("effects/mod.rs", "exile it with a page"),        # `AddCounter` on the card it just exiled
    ("effects/mod.rs", "graveyard[i]"),                # `AddCounterToBuriedSource`, a card in a graveyard
]


def main():
    rows = []
    for dirpath, _, files in os.walk(GAME):
        for f in files:
            if not f.endswith(".rs"):
                continue
            path = os.path.join(dirpath, f)
            rel = os.path.relpath(path, GAME)
            lines = open(path, encoding="utf-8").read().split("\n")
            cut = next((i for i, l in enumerate(lines) if l.startswith("#[cfg(test)]")), len(lines))
            for i, line in enumerate(lines[:cut]):
                if line.lstrip().startswith("//") or not WRITE.search(line):
                    continue
                if any(GUARD.search(l) for l in lines[max(0, i - WINDOW):i + 1]):
                    continue
                near = lines[max(0, i - 3):i + 1]
                if any(rel == r and any(frag in l for l in near) for r, frag in REVIEWED):
                    continue
                rows.append(f"{rel}:{i + 1}: {line.strip()}")
    print("\n".join(rows))
    print(f"{len(rows)} unguarded permanent-counter writes")
    if "--gate" in sys.argv and rows:
        sys.exit(1)


main()
