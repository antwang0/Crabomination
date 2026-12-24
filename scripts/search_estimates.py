#!/usr/bin/env python3
"""What the search believed in a recorded corpus (`bot_ladder --corpus DIR`).

    scripts/search_estimates.py DIR [--games N]

Records made since 2026-12-23 hold a `search` line before each searched action
(`server::game_record`). Prints, over every such line of DIR/records:

- calibration: the pick's estimate against how often that seat won;
- the same by turn, so a late over-confidence shows apart from an early one;
- picks that were not the highest estimate (a margin or a rule overruled the
  search), by the kind of move made, with the mean estimate given up;
- the largest one-turn falls in a seat's own estimate, as places to read
  (`bot_ladder --replay FILE --at LINE`).

Decisions of one game share its result, so the +- (95 %) is over games.
"""
import argparse
import collections
import json
import math
import pathlib


def kind(action):
    return action if isinstance(action, str) else next(iter(action))


def rate(rows):
    """Mean estimate, win rate and its 95 % half-width over (game, q, won)."""
    games = collections.defaultdict(list)
    for game, q, won in rows:
        games[game].append((q, won))
    n = len(rows)
    q = sum(r[1] for r in rows) / n
    w = sum(r[2] for r in rows) / n
    var = sum(sum(won - w for _, won in g) ** 2 for g in games.values())
    return f"{100 * q:6.1f} {100 * w:7.1f} +- {196 * math.sqrt(var) / n:4.1f} {n:8d} {len(games):6d}"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("dir", type=pathlib.Path)
    ap.add_argument("--games", type=int, default=None, help="only the first N games")
    args = ap.parse_args()
    winner = {}
    for line in (args.dir / "games.tsv").read_text().splitlines()[1:]:
        f = line.split("\t")
        winner[f[0]] = None if f[3] == "-" else int(f[3])

    by_q, by_turn = collections.defaultdict(list), collections.defaultdict(list)
    overruled, falls, searched = collections.defaultdict(list), [], 0
    for path in sorted((args.dir / "records").glob("*.jsonl"))[: args.games]:
        won = winner.get(path.stem)
        turn, last = 1, {}
        for at, raw in enumerate(path.read_text().splitlines()[1:]):
            # The cheap test first: most lines are actions.
            if raw.startswith('{"turn"'):
                turn = json.loads(raw)["turn"]["turn"]
            if not raw.startswith('{"search"'):
                continue
            s = json.loads(raw)["search"]
            q = s["arms"][s["pick"]][2]
            if q is None or won is None:
                continue
            searched += 1
            row = (path.stem, q, won == s["seat"])
            by_q[min(int(q * 10), 9)].append(row)
            by_turn[min((turn - 1) // 6, 4)].append(row)
            best = max(a[2] for a in s["arms"] if a[2] is not None)
            if best > q:
                overruled[kind(s["arms"][s["pick"]][0])].append(best - q)
            before = last.get(s["seat"])
            if before and 0 < turn - before[1] <= 2:
                falls.append((before[0] - q, path.stem, before[2], at, turn))
            last[s["seat"]] = (q, turn, at)
    if not searched:
        raise SystemExit("no search lines: the corpus predates them, or its pilot does not search")

    print(f"{searched} searched decisions\n\nestimate   mean    won           decisions  games")
    for b in sorted(by_q):
        print(f"{b / 10:.1f}-{(b + 1) / 10:.1f}  {rate(by_q[b])}")
    print("\nturn       mean    won           decisions  games")
    for b in sorted(by_turn):
        print(f"{f'{6 * b + 1}+' if b == 4 else f'{6 * b + 1}-{6 * b + 6}':7s}  {rate(by_turn[b])}")
    print("\npicked below the highest estimate (points given up)")
    for k, v in sorted(overruled.items(), key=lambda kv: -len(kv[1])):
        print(f"  {k:24s} {len(v):6d}  {100 * sum(v) / len(v):5.1f}")
    print("\nlargest falls between a seat's decisions a turn or two apart")
    for d, game, a, b, turn in sorted(falls, reverse=True)[:10]:
        print(f"  {100 * d:5.1f}  {game} lines {a} -> {b}, turn {turn}")


if __name__ == "__main__":
    main()
