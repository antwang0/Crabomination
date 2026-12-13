#!/usr/bin/env python3
"""Every write that GIVES a player counters asks `player_counters_locked` (CR
122.1 / 614.17: Solemnity, Suncleanser). The ninety-seventh found energy,
experience, rad and tickets bypassing Solemnity — only poison asked. A write is
a `+=` / `saturating_add` / `saturating_mul` on a player counter field under `crabomination/src/game`;
the guard must appear within WINDOW lines above it (tests and `bot.rs` are skipped).

    python3 scripts/audit_player_counter_lock.py [--gate]
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GAME = os.path.join(ROOT, "crabomination", "src", "game")
FIELD = r"(?:poison_counters|rad_counters|energy|experience|tickets)"
WRITE = re.compile(rf"\.{FIELD}\s*(?:\+=|=\s*[\w.\[\]]*\.{FIELD}\.saturating_(?:add|mul)|=\s*\w+\.saturating_mul)")
WINDOW = 30
REVIEWED: set = set()


def main():
    rows = []
    for dirpath, _, files in os.walk(GAME):
        for f in files:
            if not f.endswith(".rs"):
                continue
            path = os.path.join(dirpath, f)
            rel = os.path.relpath(path, GAME)
            if rel in REVIEWED:
                continue
            lines = open(path, encoding="utf-8").read().split("\n")
            cut = next((i for i, l in enumerate(lines) if l.startswith("#[cfg(test)]")), len(lines))
            for i, line in enumerate(lines[:cut]):
                # A write split after its `=` reads as one line.
                joined = line + (lines[i + 1].strip() if line.rstrip().endswith("=") and i + 1 < cut else "")
                if line.lstrip().startswith("//") or not WRITE.search(joined):
                    continue
                if not any("player_counters_locked" in l for l in lines[max(0, i - WINDOW):i + 1]):
                    rows.append(f"{rel}:{i + 1}: {line.strip()}")
    print("\n".join(rows))
    print(f"{len(rows)} unguarded player-counter writes")
    if "--gate" in sys.argv and rows:
        sys.exit(1)


main()
