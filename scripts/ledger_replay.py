#!/usr/bin/env python3
"""Replay a sequential stopping rule over a `bot_ladder --ledger` file.

    scripts/ledger_replay.py LEDGER --bar 50 [--z 3.0] [--min-frac 0.25]
                             [--look-every N]

Reads the pairs of the LAST run in the ledger (lines after its final header)
in `--stop-bar`'s round-robin queue order, and walks the same rule `--stop-bar`
applies: after every `--look-every` pairs (default: one per job, i.e. a look
per chunk), once at least `--min-frac` of the pairs are in, stop when the
paired estimate is `--z` standard errors from the bar, or when the remaining
pairs can no longer carry the full run's estimate across it (curtailment).

Prints where it would have stopped, the estimate there, the full run's
estimate, and whether the two verdicts agree — the check a candidate rule
needs on archived gates before it is adopted (PERF "(V15)").
"""
import argparse
import json
import math


def paired(scores):
    n = len(scores)
    if n < 2:
        return None
    mean = sum(scores) / n
    var = sum(s * s for s in scores) / n - mean * mean
    return (mean + 1) / 2, math.sqrt(max(var, 0) / n) / 2


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("ledger")
    ap.add_argument("--bar", type=float, required=True, help="win%% bar, e.g. 50")
    ap.add_argument("--z", type=float, default=3.0)
    ap.add_argument("--min-frac", type=float, default=0.25)
    ap.add_argument("--look-every", type=int, default=0, help="pairs between looks; 0 = per job")
    a = ap.parse_args()

    runs = []
    for line in open(a.ledger):
        d = json.loads(line)
        if "header" in d:
            runs.append((d, []))
        elif runs:
            runs[-1][1].append(d)
    if not runs:
        raise SystemExit("no header line: not a --ledger file")
    header, rows = runs[-1]
    # `--stop-bar` interleaves archetypes so every prefix is balanced; a plain
    # run's queue is grouped by archetype. Re-interleave: a job's rank within
    # its archetype first, then the archetype. (A no-op on a --stop-bar run.)
    jobs_by_arch = {}
    for r in rows:
        jobs_by_arch.setdefault(r["arch"], set()).add(r["job"])
    rank = {j: k for js in jobs_by_arch.values() for k, j in enumerate(sorted(js))}
    rows.sort(key=lambda r: (rank[r["job"]], r["arch"], r["pair"]))
    scores = [r["score"] for r in rows]
    total = len(scores)
    if total < 2:
        raise SystemExit("fewer than two pairs")
    bar = a.bar / 100

    stop = None
    for i in range(2, total + 1):
        boundary = (i % a.look_every == 0) if a.look_every else (i == total or rows[i]["job"] != rows[i - 1]["job"])
        if not boundary or i < a.min_frac * total or i == total:
            continue
        s = sum(scores[:i])
        left = total - i
        lo, hi = ((s - left) / total + 1) / 2, ((s + left) / total + 1) / 2
        if lo > bar or hi < bar:
            stop = (i, "curtailed")
            break
        st = paired(scores[:i])
        if st and st[1] > 0 and abs(st[0] - bar) / st[1] >= a.z:
            stop = (i, f"z {(st[0] - bar) / st[1]:+.2f}")
            break

    full_p, full_se = paired(scores)
    print(f"run: {' '.join(header.get('argv', []))}")
    print(f"full: {total} pairs, {100 * full_p:.2f} % ± {196 * full_se:.2f}")
    if stop is None:
        print("rule never stops: the gate plays every pair")
        return
    i, why = stop
    p, se = paired(scores[:i])
    agree = (p > bar) == (full_p > bar)
    print(f"stop: after {i} pairs ({100 * i / total:.0f} %), {100 * p:.2f} % ({why}); "
          f"verdict {'AGREES' if agree else 'DIFFERS'} with the full run")


if __name__ == "__main__":
    main()
