"""Learn a shortlist for paired instant-speed search from matched continuations."""
import argparse
from collections import Counter, defaultdict
import csv
import json
from pathlib import Path

import numpy as np

from fra_hidden import paired

KINDS = ("cast", "reserve", "response", "combat", "end")
WIDTH = 36


def read(path):
    with path.open() as f:
        rows = sorted(map(json.loads, f), key=lambda r: (r["game"], r["seat"], r["kind"], r["name"], str(r["arms"])))
    if not rows:
        raise ValueError("Empty replay file")
    for row in rows:
        arms = row["arms"]
        n = len(arms[0]["results"])
        if row["kind"] not in KINDS or len(arms) < 2 or not n:
            raise ValueError("Invalid replay")
        for arm in arms:
            if (len(arm["x"]) != WIDTH or not np.isfinite(arm["x"]).all()
                    or len(arm["results"]) != n or not set(arm["results"]) <= {0, .5, 1}
                    or not 0 <= arm["used"] <= n):
                raise ValueError("Invalid or unpaired branches")
    return rows


def features(row, names):
    return np.array([a["x"]+[row["name"] == name for name in names] for a in row["arms"][1:]])


def gains(row):
    y = np.array([a["results"] for a in row["arms"]])
    return (y[1:]-y[0]).mean(axis=1)


def fit(rows):
    counts = Counter(r["name"] for r in rows)
    names = sorted(n for n, c in counts.items() if c >= 6)
    x, y, weights = [], [], []
    for r in rows:
        x.extend(features(r, names))
        d = gains(r)
        y.extend(d)
        weights.extend([1/len(d)]*len(d))
    x, y, w = map(np.asarray, (x, y, weights))
    # One unit of weight per position, including those with many targets.
    beta = np.linalg.solve(x.T @ (w[:, None]*x) + 6*np.eye(x.shape[1]), x.T @ (w*y))
    # Allocate search to roughly the top quarter of opportunities in each
    # window on training data. Reject predicted losses over three points.
    scores = defaultdict(list)
    for r in rows:
        scores[r["kind"]].append(max(features(r, names) @ beta))
    thresholds = []
    for i, kind in enumerate(KINDS):
        cutoff = max(-.03, float(np.quantile(scores[kind], .75))) if scores[kind] else 1.
        thresholds.append(cutoff)
        beta[i] -= cutoff
    return dict(version=1, weights=beta.tolist(), names=names, margin=0.,
                search_margin=.025, thresholds=thresholds)


def select(model, row):
    score = features(row, model["names"]) @ model["weights"]
    return 1+int(np.argmax(score)) if max(score) > model["margin"] else 0


def summarize(rows, model, table):
    table.writerow("window roots proposed gain_pp hold_options later_cast_pct hold_delta_pp target_options".split())
    for kind in ("all", *KINDS):
        part = [r for r in rows if kind == "all" or r["kind"] == kind]
        gain, held, used, targets = [], [], [], 0
        changes = 0
        for r in part:
            i = select(model, r)
            gain.append(gains(r)[i-1] if i else 0.)
            changes += int(i > 0)
            for j, arm in enumerate(r["arms"][1:]):
                if arm["hold"]:
                    held.append(gains(r)[j])
                    used.append(arm["used"]/len(arm["results"]))
                targets += int(arm["x"][5] == 0 and not arm["hold"] and not arm["action"].startswith("Pass"))
        pct = lambda a: round(100*np.mean(a), 3) if a else ""
        table.writerow([kind,len(part),changes,pct(gain),len(held),pct(used),pct(held),targets])


def by_action(rows, table):
    """Compare repeated actions within each position before averaging positions."""
    grouped = defaultdict(list)
    for r in rows:
        window = r["step"] if r["kind"] == "combat" else r["kind"]
        options = defaultdict(list)
        for arm, delta in zip(r["arms"][1:], gains(r)):
            if arm["hold"]:
                kind = "hold" if arm["action"] == "PassPriority" else "other spell preserving mana"
            elif arm["action"] == "PassPriority":
                kind = "pass"
            else:
                kind = "cast" if arm["x"][5] else "change target or mode"
            options[kind].append(delta)
        for kind, outcomes in options.items():
            grouped[window,kind].append(np.mean(outcomes))
    table.writerow(["window","alternative","positions","gain_pp","better","equal","worse"])
    for (window,kind), values in sorted(grouped.items()):
        v = np.asarray(values)
        table.writerow([window,kind,len(v),round(100*v.mean(),3),
                        sum(v>0),sum(v==0),sum(v<0)])


def trial(folder, swaps=False):
    prefix = "swaps-" if swaps else ""
    def scores(arm):
        with (folder/f"{prefix}{arm}.tsv").open() as stream:
            header, *data = csv.reader(stream,delimiter="\t")
        values = np.array([r[1:] for r in data], int)
        if np.any(values[:,::2]+values[:,1::2] > 2):
            raise ValueError("Expected one pair per deck")
        return header, [r[0] for r in data], .5+(values[:,::2]-values[:,1::2])/4
    h, opps, base = scores("base")
    other, opponents, new = scores("trial")
    if h != other or opps != opponents or len(opps) < 2:
        raise ValueError("Unmatched field")
    if swaps:
        if base.shape[1] != 6:
            raise ValueError("Expected three original lists and three swaps")
        with (folder/"swaps.tsv").open("w") as out:
            table = csv.writer(out, delimiter="\t")
            table.writerow("list swap base_pp base_half95 trial_pp trial_half95 change_pp change_half95".split())
            for i in range(3):
                names = [Path(h[1+2*j].removesuffix(" wins")).stem for j in (i, i+3)]
                a,b = [100*(s[:,i+3]-s[:,i]) for s in (base,new)]
                table.writerow([*names, *(f"{v:.3f}" for delta in (a,b,b-a)
                                           for v in (delta.mean(), paired(delta,np.arange(len(delta)))))])
        h, base, new = h[:7], base[:,:3], new[:,:3]
    output = "swaps-originals.tsv" if swaps else "games.tsv"
    groups = [("all", slice(None))]
    if not swaps:
        groups.extend([("tournament",slice(0,3)), ("stress",slice(3,None))])
    groups.extend((Path(col.removesuffix(" wins")).stem, [i]) for i,col in enumerate(h[1::2]))
    with (folder/output).open("w") as out:
        table = csv.writer(out,delimiter="\t")
        table.writerow("deck baseline_pct trial_pct delta_pp half95".split())
        for name, idx in groups:
            a,b = [100*s[:,idx].mean(axis=1) for s in (base,new)]
            table.writerow([name, *(f"{v:.3f}" for v in (a.mean(),b.mean(),(b-a).mean(),
                                                            paired(b-a,np.arange(len(a)))))])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("task",choices=["train","eval","games","swaps"])
    args = parser.parse_args()
    d = args.directory
    if args.task in ("games", "swaps"):
        return trial(d, args.task == "swaps")
    train = read(d/"train.jsonl")
    path = d/"model.json"
    if args.task == "train":
        model = fit(train)
        path.write_text(json.dumps(model, sort_keys=True, allow_nan=False, indent=2)+"\n")
        rows = train
    else:
        model = json.loads(path.read_text())
        rows = read(d/"valid.jsonl")
        if {r["game"] for r in train} & {r["game"] for r in rows}:
            raise ValueError("Training and evaluation share shuffle seeds")
    with (d/f"{args.task}-replay.tsv").open("w") as stream:
        summarize(rows, model, csv.writer(stream,delimiter="\t"))
    with (d/f"{args.task}-actions.tsv").open("w") as stream:
        by_action(rows, csv.writer(stream,delimiter="\t"))


if __name__ == "__main__":
    main()
