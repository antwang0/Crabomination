#!/usr/bin/env python3
"""Summary of `corpus_regret --a A --b B` rows: what A's move wins over B's, in points of win chance.

    scripts/regret_pair.py ROWS.jsonl...

"A differing spot" averages the spots where the two bots chose differently; "a decision" spreads that over every spot asked.
Decisions a game counts both seats. Intervals are 95 %.
"""
import collections
import json
import math
import sys


def est(v):
    n, m = len(v), sum(v) / len(v)
    sd = math.sqrt(sum((x - m) ** 2 for x in v) / max(n - 1, 1))
    return m * 100, 196 * sd / math.sqrt(n)


def turns(t):
    return "turn 1-8" if t <= 8 else "turn 9-16" if t <= 16 else "turn 17+"


for path in sys.argv[1:]:
    rows = [json.loads(line) for line in open(path) if line.startswith("{")]
    same = [r for r in rows if r.get("same")]
    diff = [r for r in rows if "gain" in r]
    asked = len(same) + len(diff)
    per_game = next((r["chances_a_game"] for r in rows if "chances_a_game" in r), 0)
    print(f"{path}: {asked} spots asked, {len(diff)} differ, {per_game:.1f} such decisions a game")
    if not diff:
        continue
    print("  a differing spot  %+.2f +- %.2f" % est([r["gain"] for r in diff]))
    print("  a decision        %+.3f +- %.3f" % est([r["gain"] for r in diff] + [0.0] * len(same)))
    groups = collections.defaultdict(list)
    for r in diff:
        groups[r["class"]].append(r["gain"])
        groups[turns(r["turn"])].append(r["gain"])
    for k, v in sorted(groups.items()):
        if len(v) >= 8:
            print("  %-34s %4d  %+.2f +- %.2f" % (k, len(v), *est(v)))
