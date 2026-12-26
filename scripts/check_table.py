#!/usr/bin/env python3
"""What each version of the search's double-check is worth, from `corpus_regret --table` rows.

    scripts/check_table.py ROWS.jsonl [--games even|odd] [--per-game N] [--only NAME,...] [--top 30]

Every version is read on the same spots: its pick there, and that pick's result in the 64 full games of `truth` (other worlds than
the check saw) less the current pilot's (`picks[0]`). `points` is that gain spread over a game: a mean a searched spot times the
searched decisions a seat has in a game. Intervals are 95 %, clustered by game. A version is named CHECK/WORLDS/tK: which playouts
(`CHECKS` in corpus_regret.rs), in how many worlds, over the search's K best arms and the rule bot's move (t0: its pick against the
rule bot's move, and only where they differ, which is the adopted `-vf16-vp`). `+mM` asks a challenger to beat the standing pick by M.
CPU a move is search and check together, over the current pilot's.
"""
import argparse
import collections
import json
import math

ap = argparse.ArgumentParser()
ap.add_argument("rows")
ap.add_argument("--games", choices=["even", "odd"])
ap.add_argument("--per-game", type=float, default=30.0, help="searched decisions a seat a game")
ap.add_argument("--only")
ap.add_argument("--names", default="", help="names of the other pilots asked, comma separated")
ap.add_argument("--top", type=int, default=30)
a = ap.parse_args()

rows = [json.loads(x) for x in open(a.rows) if x.startswith("{")]
unsearched = sum(1 for r in rows if r.get("unsearched"))
rows = [r for r in rows if "truth" in r and (not a.games or r["game"] % 2 == (a.games == "odd"))]
mean = lambda v: sum(v) / len(v)


CHECKS = ["net3", "mat3", "mat6", "matfull"]  # `secs` is in the tool's order, `checks` in the alphabet's


def checked(r, k):
    """The moves a check of the search's `k` best looks at (`MctsBot::best_checked`)."""
    stands, s, rule = r["unchecked"], r["search"], r["rule"]
    if k == 0:
        return [] if rule is None or rule == s else [s, rule]
    of = [s] + [i for i in range(len(r["visits"])) if i not in (s, rule)][: k - 1]
    of += [i for i in (stands, rule) if i is not None and i not in of]
    return of if len(of) > 1 else []


def cpu(r, check, worlds, k):
    """CPU seconds of that check here: each of its playouts at what this spot's cost on average."""
    took = r["secs"][len(r["picks"]) + CHECKS.index(check)]
    return len(checked(r, k)) * worlds * took / sum(map(len, r["checks"][check]))


def best_of(r, check, worlds, k, margin):
    """The move `check` would pick in its first `worlds` worlds."""
    v = [mean([x if x is not None else 0.0 for x in m[:worlds]]) for m in r["checks"][check]]
    stands, s, rule = r["unchecked"], r["search"], r["rule"]
    if k == 0:
        if rule is None or rule == s:
            return stands
        gap = v[s] - v[rule]
        return s if gap > 0 else rule if gap < 0 else stands
    best = stands
    for i in checked(r, k):
        if v[i] > v[best]:
            best = i
    return best if v[best] > v[stands] + margin else stands


def score(name, pick, cost):
    by_game = collections.defaultdict(list)
    changed = 0
    for r in rows:
        p = pick(r)
        g = mean(r["truth"][p]) - mean(r["truth"][r["picks"][0]])
        changed += p != r["picks"][0]
        by_game[r["game"]].append(g)
    n = len(rows)
    m = sum(map(sum, by_game.values())) / n
    var = sum((sum(v) - m * len(v)) ** 2 for v in by_game.values()) / n**2
    return name, changed / n, 100 * m * a.per_game, 196 * math.sqrt(var) * a.per_game, mean([cost(r) for r in rows]) / today


alone = lambda r: r["secs"][0] - cpu(r, "net3", 16, 0)
today = mean([r["secs"][0] for r in rows])
out = []
for check in rows[0]["checks"]:
    have = len(rows[0]["checks"][check][0])
    for worlds in (8, 16, 32, 64):
        for k in (0, 1, 2, 3, 4):
            for margin in (0.0, 0.02) if k else (0.0,):
                if worlds <= have:
                    name = f"{check}/{worlds}/t{k}" + (f"+m{margin}" if margin else "")
                    out.append(score(name, lambda r: best_of(r, check, worlds, k, margin), lambda r: alone(r) + cpu(r, check, worlds, k)))
others = a.names.split(",") if a.names else []
for i in range(1, len(rows[0]["picks"])):
    out.append(score(f"pilot:{others[i - 1] if i <= len(others) else i}", lambda r: r["picks"][i], lambda r: r["secs"][i]))
out.append(score("no check at all", lambda r: r["unchecked"], alone))
out.append(score("the rule bot's move", lambda r: r["rule"] if r["rule"] is not None else r["unchecked"], lambda r: 0.0))
if a.only:
    out = [o for o in out if o[0] in a.only.split(",")]
print(f"{len(rows)} searched spots in {len({r['game'] for r in rows})} games ({unsearched} more looked at, not searched)")
for i, s in enumerate(["the pilot"] + others + CHECKS):
    per = "" if i <= len(others) else f" for {mean([len(r['truth']) for r in rows]):.1f} moves in 64 worlds"
    print(f"  {s}: {mean([r['secs'][i] for r in rows]):.2f} CPU s a spot{per}")
print("  version                      changed   points a game a seat over the current pilot   CPU a move")
for name, c, m, e, t in sorted(out, key=lambda o: -o[2])[: a.top]:
    print(f"  {name:28s} {100 * c:5.1f} %   {m:+6.2f} +- {e:5.2f}   {t:.2f}x")
