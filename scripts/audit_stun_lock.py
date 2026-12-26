#!/usr/bin/env python3
"""Every effect that can take a stun counter off a BATTLEFIELD permanent asks
Fear of Sleep Paralysis's lock ("stun counters can't be removed from
permanents your opponents control") — `counter_removable` / `stun_locked_on` /
`stun_counters_stay`. The ninety-eighth found the any-kind removers (Thrull
Parasite's one counter, "up to N", "remove all counters", the "from among"
picks) bypassing the guard that the stun-only `RemoveCounter` and the untap
steps asked.

A removal is `.remove_counters(<a kind that isn't a literal non-stun type>` or
`.counters.clear()` under `crabomination/src/game`; a guard must appear within
WINDOW lines above it. REVIEWED rows remove from a card off the battlefield,
pay a cost (validated by the activation gate, not here), or are stun-safe.

    python3 scripts/audit_stun_lock.py [--gate]
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GAME = os.path.join(ROOT, "crabomination", "src", "game")
WRITE = re.compile(r"\.remove_counters\((?!\s*(?:crate::card::)?CounterType::(?!Stun)\w+)|\.counters\.clear\(\)")
GUARD = re.compile(r"counter_removable|stun_locked_on|stun_counters_stay|stun_locked\b|stun_stays")
WINDOW = 40
REVIEWED = [
    ("actions.rs", "remove_counters(*kind, 1)"),       # a spell's "remove N counters" additional cost (printed kind)
    ("actions.rs", "remove_counters(kind, count)"),    # remove-counter activation costs (CR 602.5b)
    ("actions.rs", "remove_counters(kind, had)"),      # "remove all <kind> counters" costs
    ("actions.rs", "remove_counters(kind, x)"),        # an X-counter cost
    ("actions.rs", "remove_counters(k, 1)"),           # "remove N counters from among" costs
    ("actions.rs", "remove_counters(k, take)"),        # the same costs' drain
    ("stack.rs", "current - max"),                     # CR 122.4 max-counters SBA (printed kind)
    ("stack.rs", "remove_counters(kind, n)"),          # Freyalise's Winds' wind counters (printed kind)
    ("stack.rs", "remove_counters(*kind, 1) == 0"),    # Bewitching Leechcraft's +1/+1 counter (printed kind)
    ("stack.rs", "remove_counters(crate::card::CounterType::Stun, 1)"),  # `stun_shed`: its callers ask
    ("stack.rs", "counters.clear()"),                  # zone changes: the object left the battlefield
    ("contraptions.rs", "counters.clear()"),           # a Contraption bound for the scrapyard
    ("exile_return.rs", "counters.clear()"),           # a returning exiled card
    ("effects/movement.rs", "counters.clear()"),       # a zone change
    ("effects/movement.rs", "remove_counters(kind, amount)"),  # Soul Echo's echo counters
    ("effects/movement.rs", "if single { 1 } else"),   # damage prevented by removing a printed kind
    ("combat.rs", "remove_counters(counter, removed)"),  # the same, combat damage
    ("linked_exile_counter_cast.rs", "remove_counters(k"),  # counters on exiled cards
    ("exiled_ticks.rs", "remove_counters(kind, 1)"),  # scream / delay / hone counters, on exiled cards
    ("effects/mod.rs", "f.remove_counters(*kind, moved)"),  # a printed kind split off the source
    ("effects/mod.rs", "c.remove_counters(*kind, n)"),      # "remove any number of <printed kind> from ~"
    ("effects/mod.rs", "remove_counters(*counter, u32::MAX)"),  # an exiled card returning
    ("effects/dice_choices.rs", "remove_counters(kind, 1)"),    # a die-shift counter (printed kind)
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
    print(f"{len(rows)} unguarded counter removals")
    if "--gate" in sys.argv and rows:
        sys.exit(1)


main()
