#!/usr/bin/env python3
"""Refit the FRA deck value (`nets/deck-value-fra.json`) to another pilot's games.

The value was trained on the scored pilot's games. A corpus played by another
pilot (the client's search, `bot_ladder --corpus`) says where that pilot wins
more or less than the value expects:

    logit P(a beats b) = beta (V(a) - V(b)) + sum_k g_k (n_k(a) - n_k(b))

`V` the compiled value, `n_k` a deck's count of nonland cards in group k (a
colour, or a colour and creature / not). `g` is ridge-fitted, the ridge picked
by cross-validation over DECKS (both decks of a held-out game unseen), so a
correction the games don't support comes out near zero. `--write` adds
`shrink * g_k / beta` to each card's additive weight `a`: the same
`DeckValue`, nothing in the builder changes. Half by default: a builder picks
the decks the offsets flatter most, so their errors are picked too.

    fra_card_eval --deck-rr decks.jsonl --out DIR --rounds 0      values.tsv, cards.tsv
    scripts/deck_value_pilot.py decks.jsonl DIR games.tsv [more.tsv ..] [--write NEW.json]
    fra_card_eval --ab --trial value-vs-adopted                   with CRAB_DECK_VALUE=NEW.json: the gate

A games file is a corpus's `games.tsv` (deck0, deck1, winner_seat by header) or
`--deck-rr`'s (`a b wins_a wins_b`). ML_NOTES "x63b".
"""
import argparse
import csv
import json
import os

import numpy as np

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BASICS = ("Plains", "Island", "Swamp", "Mountain", "Forest")


def read_games(path):
    lines = open(path).read().splitlines()
    if lines[0].startswith("game\t"):
        rows = csv.DictReader(lines, delimiter="\t")
        return [(int(r["deck0"]), int(r["deck1"]), int(r["winner_seat"] == "0"), 1) for r in rows if r["winner_seat"] in "01"]
    rows = [tuple(map(int, l.split("\t"))) for l in lines]
    return [(a, b, x, x + y) for a, b, x, y in rows if x + y]


def groups(card, how):
    """The groups a card counts in, with weights (a gold card splits)."""
    types, colours = card
    kind = "c" if "Creature" in types else "n"
    out = {}
    if "colour" in how:
        for c in colours:
            out[c] = 1 / len(colours)
    if "type" in how:
        out["creature" if kind == "c" else "spell"] = 1.0
    if "both" in how:
        for c in colours or ["none"]:
            out[c + kind] = 1 / max(len(colours), 1)
    return out


def fit(X, y, n, ridge):
    """Binomial logit, ridge on every column but the first (V) and no intercept."""
    w = np.zeros(X.shape[1])
    R = np.diag([0.0] + [ridge] * (X.shape[1] - 1))
    for _ in range(40):
        p = 1 / (1 + np.exp(-X @ w))
        H = (X * (n * p * (1 - p))[:, None]).T @ X + R + 1e-9 * np.eye(len(w))
        w = w + np.linalg.solve(H, X.T @ (y - n * p) - R @ w)
    return w


def ll(X, y, n, w):
    p = np.clip(1 / (1 + np.exp(-X @ w)), 1e-9, 1 - 1e-9)
    return np.sum(y * np.log(p) + (n - y) * np.log(1 - p))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("decks")
    ap.add_argument("dir", help="--deck-rr's DIR")
    ap.add_argument("games", nargs="+")
    ap.add_argument("--groups", default="colour+type", help="colour, type, colour+type or both (each colour x creature / not)")
    ap.add_argument("--ridge", type=float, help="fix the ridge instead of cross-validating it")
    ap.add_argument("--shrink", type=float, default=0.5, help="the share of the fitted offsets --write applies")
    ap.add_argument("--write", metavar="NEW.json")
    a = ap.parse_args()

    decks = [json.loads(l)["main"] for l in open(a.decks)]
    value = np.array([float(l.split("\t")[1]) for l in open(f"{a.dir}/values.tsv")])
    cards = {}
    for l in open(f"{a.dir}/cards.tsv").read().splitlines():
        name, types, _, colours = l.split("\t")
        if "Land" not in types and name not in BASICS:
            cards[name] = (types.split(","), [c for c in colours.split(",") if c])
    keys = sorted({k for c in cards.values() for k in groups(c, a.groups)})
    N = np.zeros((len(decks), len(keys)))
    for i, d in enumerate(decks):
        for name in d:
            for k, w in groups(cards[name], a.groups).items() if name in cards else ():
                N[i, keys.index(k)] += w
    games = [g for p in a.games for g in read_games(p)]
    A, B = (np.array([g[i] for g in games]) for i in (0, 1))
    y, n = (np.array([g[i] for g in games], float) for i in (2, 3))
    X = np.column_stack([value[A] - value[B], N[A] - N[B]])

    # Decks into folds; a game is scored when both its decks are held out of
    # the training games' decks (neither side seen).
    rng = np.random.default_rng(1)
    grid = [10, 30, 100, 300, 1000, 3000, 10000, 1e6]
    score = np.zeros(len(grid))
    total = 0
    for _ in range(20):
        fold = rng.integers(0, 3, len(decks))
        for f in range(3):
            test = (fold[A] == f) & (fold[B] == f)
            train = (fold[A] != f) & (fold[B] != f)
            total += n[test].sum()
            for j, r in enumerate(grid):
                score[j] += ll(X[test], y[test], n[test], fit(X[train], y[train], n[train], r))
    print(f"{int(n.sum())} games, {len(decks)} decks; held-out log-loss by ridge (unseen decks; 1e6 = the value alone):")
    print("  " + "  ".join(f"{r:g}: {-s / total:.4f}" for r, s in zip(grid, score)))
    ridge = a.ridge if a.ridge is not None else grid[int(np.argmax(score))]
    w = fit(X, y, n, ridge)
    # Cluster-robust errors by deck.
    p = 1 / (1 + np.exp(-X @ w))
    H = np.linalg.inv((X * (n * p * (1 - p))[:, None]).T @ X + np.diag([1e-9] + [ridge] * len(keys)))
    S = np.zeros((len(decks), X.shape[1]))
    np.add.at(S, A, X * (y - n * p)[:, None])
    np.add.at(S, B, X * (y - n * p)[:, None])
    V = H @ (S.T @ S - (X * ((y - n * p) ** 2)[:, None]).T @ X) @ H
    se = np.sqrt(np.maximum(np.diag(V), 0))
    print(f"ridge {ridge:g}: beta {w[0]:.3f} +-{se[0]:.3f} (1 = the value is this pilot's too)")
    for k, g, s in zip(keys, w[1:], se[1:]):
        print(f"  {k:<14} {g:+.3f} +-{s:.3f} per card")
    if a.write:
        doc = json.load(open(f"{ROOT}/nets/deck-value-fra.json"))
        for i, name in enumerate(doc["cards"]):
            if name in cards:
                doc["a"][i] += a.shrink * sum(wt * w[1 + keys.index(k)] for k, wt in groups(cards[name], a.groups).items()) / w[0]
        doc["arm"] += "+pilot"
        json.dump(doc, open(a.write, "w"))
        print("wrote", a.write)


if __name__ == "__main__":
    main()
