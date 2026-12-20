"""Fit a conditional hand allocator and score paired FRA hidden-deal trials."""
import argparse
import csv
import json
from pathlib import Path

import numpy as np

FEATURES = ("land", "flash", "creature", "cheap", "expensive", "land_missed",
            "slow_open", "flash_open", "slow_held_fits", "land_open", "land_five",
            "flash_missed", "slow_fits", "creature_fits", "land_late", "flash_fits",
            "slow_missed", "slow_above_curve")
HISTORY = [5, 6, 7, 8, 9, 11, 16]
EVENTS = ("land", "instant_speed", "counter", "damage_destroy", "trick")


def fit(choices, history):
    """Conditional logit with a ridge penalty. Each copy is a separate choice."""
    masks = sorted({v for row in choices for v in row})
    if not masks or masks[0] < 0 or masks[-1] >= 1 << len(FEATURES):
        raise ValueError("Missing or incompatible training features")
    x = ((np.array(masks)[:, None] >> np.arange(len(FEATURES))) & 1).astype(float)
    if not history:
        x[:, HISTORY] = 0
    index = {v: i for i, v in enumerate(masks)}
    counts = np.zeros((len(choices), len(masks)))
    target = np.zeros(len(masks))
    for i, row in enumerate(choices):
        target[index[row[0]]] += 1
        for v in row:
            counts[i, index[v]] += 1
    # Full-batch Newton steps. The Hessian is the sum of the within-menu
    # feature covariances plus a small prior on each coefficient.
    w = np.zeros(x.shape[1])
    for _ in range(25):
        logits = x @ w
        p = counts * np.exp(logits - logits.max())
        p /= p.sum(axis=1, keepdims=True)
        expected = p.sum(axis=0)
        mu = p @ x
        gradient = (expected - target) @ x + 2*w
        hessian = x.T @ (expected[:, None]*x) - mu.T @ mu + 2*np.eye(len(w))
        delta = np.linalg.solve(hessian, gradient)
        w -= delta / max(1., abs(delta).max())
        if abs(delta).max() < 1e-7:
            break
    return w


def read(path):
    with path.open() as f:
        return [json.loads(line) for line in f]


def train(folder):
    data = read(folder / "train.jsonl")
    choices = [row for obs in data for row in obs["choices"] if len(row) > 1]
    print(len({r["seed"] for r in data}), "games,", len(choices), "hand choices")
    for name in ("board", "learned"):
        weights = fit(choices, name == "learned")
        model = dict(version=1, weights=weights.tolist(), features=FEATURES)
        (folder / f"{name}.json").write_text(json.dumps(model, allow_nan=False, indent=2)+"\n")


def keys(rows):
    ids = [(r["seed"], r["turn"], r["seat"]) for r in rows]
    if not ids or len(ids) != len(set(ids)):
        raise ValueError("Missing or duplicate positions")
    return [(i, r["hand"], r["truth"], r["n"]) for i, r in zip(ids, rows)]


def metrics(rows):
    n = np.array([r["n"] for r in rows])
    cards = np.array([r["cards"] for r in rows])
    y = np.array([r["truth"] for r in rows], float)
    p = np.array([r["events"] for r in rows])/n[:, None]
    brier = (p-y)**2
    scores = dict(hand_hit=np.array([r["hits"] for r in rows])/n/cards,
                  hand_brier=np.array([r["brier"] for r in rows]),
                  true_card_nll=np.array([r["ll"] for r in rows])/cards,
                  event_brier=brier.mean(axis=1), interaction_brier=brier[:, 1:].mean(axis=1))
    scores.update(zip(EVENTS, brier.T))
    return scores, p, y


def paired(delta, games):
    # Cluster-robust standard error of a position-weighted paired difference.
    _, idx = np.unique(games, return_inverse=True)
    sums = np.bincount(idx, weights=delta-delta.mean())
    k = len(sums)
    if k < 2:
        raise ValueError("Need multiple games")
    return 1.96*np.sqrt((sums @ sums)*k/(k-1))/len(delta)


def score(folder):
    used = {r["seed"] for r in read(folder / "train.jsonl")}
    with (folder / "results.tsv").open("w") as out, (folder / "calibration.tsv").open("w") as cal:
        table = csv.writer(out, delimiter="\t")
        bins = csv.writer(cal, delimiter="\t")
        table.writerow("field model metric mean delta_vs_evidence half95".split())
        bins.writerow("field model event bin positions forecast frequency".split())
        for field in ("native", "client"):
            baseline = read(folder / f"{field}-evidence.jsonl")
            key = keys(baseline)
            games = [r["seed"] for r in baseline]
            if used.intersection(games):
                raise ValueError("Game overlap")
            used.update(games)
            base = metrics(baseline)[0]
            comparison = {}
            for name in ("evidence", "posterior", "board", "learned", "tempered", "floor"):
                rows = read(folder / f"{field}-{name}.jsonl")
                if key != keys(rows):
                    raise ValueError(f"Unpaired observations for {field} {name}")
                scores, p, y = metrics(rows)
                comparison[name] = scores
                ess = np.array([r["ess"] for r in rows])
                print(field, name, len(set(games)), "games", len(rows), "views",
                      "median effective decks", round(np.median(ess), 2),
                      "below 3", round((ess < 3).mean(), 4))
                for metric, v in scores.items():
                    delta = v-base[metric]
                    table.writerow([field, name, metric, f"{v.mean():.7f}",
                                    f"{delta.mean():+.7f}", f"{paired(delta, games):.7f}"])
                for j, event in enumerate(EVENTS):
                    for b in range(10):
                        keep = np.minimum((10*p[:, j]).astype(int), 9) == b
                        if keep.any():
                            bins.writerow([field, name, event, b, int(keep.sum()),
                                           p[keep,j].mean(), y[keep,j].mean()])

            for a, b in (("learned", "board"), ("tempered", "floor"), ("tempered", "learned")):
                for metric in ("hand_brier", "event_brier"):
                    delta = comparison[a][metric]-comparison[b][metric]
                    print(field, a, "minus", b, metric, f"{delta.mean():+.6f} ±{paired(delta, games):.6f}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["train", "score"])
    parser.add_argument("folder", type=Path)
    args = parser.parse_args()
    (train if args.action == "train" else score)(args.folder)
