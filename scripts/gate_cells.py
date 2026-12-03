#!/usr/bin/env python3
"""Fail-fast gate over bot_ladder cells (2026-12-02, x20 item 20).

A gate is a list of cells, each one `bot_ladder` command, and the usual rule
"every cell >= BAR (and the pool's mean >= POOL_BAR)". This runner plays the
cells in order with `--stop-bar BAR` (sequential early stopping inside a
cell, see bot_ladder's `--stop-bar`) and stops the whole gate as soon as a
cell is decided below the bar: the remaining cells cannot rescue an
every-cell rule. Cells whose output file already holds a result are reused,
so a stopped gate resumes where it left off.

usage: gate_cells.py CELLS_FILE --bar 49.8 [--pool-bar 50.0]

CELLS_FILE: one cell per line, `NAME<TAB>ENV=.. ENV=..<TAB>bot_ladder args`,
`#` comments allowed. Each cell writes NAME.txt in the current directory.
Exit status: 0 pass, 1 fail, 2 error.
"""
import argparse
import os
import re
import shlex
import subprocess
import sys

WIN = re.compile(r"A win%\s+([0-9.]+)%\s+\[([0-9.]+)%, ([0-9.]+)%\]")


def result(path):
    """(win%, lo, hi, stopped_early) from a finished cell's output, or None."""
    if not os.path.exists(path):
        return None
    text = open(path, encoding="utf-8", errors="replace").read()
    wins = WIN.findall(text)
    if not wins:
        return None
    p, lo, hi = map(float, wins[-1])
    return p, lo, hi, "early stop:" in text and "not triggered" not in text


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cells")
    ap.add_argument("--bar", type=float, required=True)
    ap.add_argument("--pool-bar", type=float)
    ap.add_argument("--ladder", default="./bot_ladder")
    a = ap.parse_args()
    cells = []
    for line in open(a.cells):
        line = line.rstrip("\n")
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        name, env, args = line.split("\t")
        cells.append((name, env, args))
    got = []
    for name, env, args in cells:
        out = f"{name}.txt"
        r = result(out)
        if r is None:
            e = dict(os.environ)
            for kv in shlex.split(env):
                k, v = kv.split("=", 1)
                e[k] = v
            cmd = [a.ladder, *shlex.split(args), "--stop-bar", str(a.bar)]
            with open(out, "w") as f:
                rc = subprocess.call(cmd, stdout=f, stderr=subprocess.STDOUT, env=e)
            r = result(out)
            if rc != 0 or r is None:
                print(f"{name}: ERROR (exit {rc}, see {out})")
                return 2
        p, lo, hi, early = r
        got.append(p)
        verdict = "pass" if p >= a.bar else "FAIL"
        print(f"{name}: {p:.1f}% [{lo:.1f}, {hi:.1f}]{' (stopped early)' if early else ''} {verdict}", flush=True)
        if p < a.bar:
            left = len(cells) - len(got)
            print(f"GATE FAIL at {name}: below {a.bar}; {left} cell(s) not played")
            return 1
    if a.pool_bar is not None:
        pool = sum(got) / len(got)
        print(f"pool mean {pool:.2f} vs {a.pool_bar}")
        if pool < a.pool_bar:
            print("GATE FAIL on the pool")
            return 1
    print("GATE PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
