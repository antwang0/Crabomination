"""Train the small FRA V10 residual and advantage heads over frozen V9 roots."""
import argparse
import ast
from collections import Counter
import csv
import json
from pathlib import Path

import numpy as np

VARIANTS = ("v10a", "v10b", "v10c", "v10d")
MARGIN = .025


def read(directory, split):
    with (directory / f"{split}.tsv").open() as audit, (directory / f"{split}.jsonl").open() as data:
        return [(json.loads(line), meta) for line, meta in
                zip(data, csv.DictReader(audit, delimiter="\t"), strict=True)]


def arrays(rows, base, ids):
    xs, values, original = [], [], []
    sizes = np.array([len(row["actions"]) for row, _ in rows])
    start = sizes.cumsum() - sizes
    idx = np.repeat(np.arange(len(rows)), sizes)
    for (row, audit), p in zip(rows, base, strict=True):
        original.append(len(xs) + ast.literal_eval(audit["order"]).index(0))
        for a in row["actions"]:
            xs.append(a["features"] + [p] + row["state"]["global"][:8]
                      + [c == i for c in a["cards"] for i in ids])
            values.append(a["value"])
    x = np.array(xs, dtype=np.float64)
    assert x.shape == (sum(sizes), 54 + 3*len(ids))
    return x, np.array(values), np.array(original), sizes, start, idx


def center(v, idx, start, sizes):
    return v - (np.add.reduceat(v, start) / sizes)[idx]


def fit(data, rows, variant, seed):
    x, y, _, sizes, start, idx = data
    # V10a omits the graveyard and draw-clock features. V10b omits mana.
    # Keep V9, card identity, basic globals and action types in every arm.
    mask = np.ones(x.shape[1])
    if variant == "v10a":
        mask[29:45] = 0
    elif variant == "v10b":
        mask[7:29] = 0
    x = x * mask
    weights = np.ones(len(sizes))
    if variant == "specialist":
        weights = np.array([r["weight"] for r, _ in rows])
    if variant == "v10d":
        # Extra emphasis on sparse decisions and confirmed training gains.
        weights = np.array([r["weight"] * dict(land=1, yard=3, mill=8)[a["category"]]
                            for r, a in rows])
    w = (weights / sizes / weights.sum())[idx]
    y_adv = center(y, idx, start, sizes)
    y_res = y - x[:, 45]
    rng = np.random.default_rng(seed)
    params = [rng.normal(0, .09, (x.shape[1], 32)), np.zeros(32),
              rng.normal(0, .025, (32, 2)), np.zeros(2)]
    m, v = [[np.zeros_like(a) for a in params] for _ in range(2)]
    for t in range(1, 151):
        first, bias, heads, intercept = params
        h = np.tanh(x @ first + bias)
        pred = h @ heads + intercept
        # Squared loss on the action value residual and on the within-root
        # advantage. Project the latter's gradient onto the centred subspace.
        adv = center(pred[:, 1], idx, start, sizes) - y_adv
        grad = np.column_stack((w * (pred[:, 0] - y_res),
                                4 * center(w * adv, idx, start, sizes)))
        delta = (grad @ heads.T) * (1 - h*h)
        gradients = [x.T @ delta, delta.sum(0), h.T @ grad, grad.sum(0)]
        for p, g, a, b in zip(params, gradients, m, v):
            a *= .9
            a += .1 * g
            b *= .999
            b += .001 * g*g
            p *= 1 - .0005
            p -= .006 * (a / (1-.9**t)) / (np.sqrt(b / (1-.999**t)) + 1e-8)
    first *= mask[:, None]
    return params


def predict(model, x):
    h = np.tanh(x @ np.array(model["hidden"]).T + model["bias"])
    return h @ model["heads"] + model["intercept"]


def train(data, rows, variant, ids):
    # Concatenating hidden units folds the three-seed average into one pass.
    runs = [fit(data, rows, variant, seed) for seed in (43, 97, 151)]
    W, b, H, c = zip(*runs)
    model = dict(version=1, mana=True, yard=True, margin=MARGIN, ids=ids,
                 hidden=np.vstack([w.T for w in W]).tolist(),
                 bias=np.concatenate(b).tolist(), heads=(np.vstack(H)/len(runs)).tolist(),
                 intercept=np.mean(c, axis=0).tolist())
    model["probe"] = data[0][0].tolist()
    model["expected"] = predict(model, data[0][:1])[0].tolist()
    return model


def validate(name, model, data, rows):
    x, y, original, sizes, start, idx = data
    z = predict(model, x) if model else np.zeros((len(y), 2))
    q = np.clip(x[:, 45] + z[:, 0], 0, 1)
    # Compare predicted win share against the same paired rollout targets.
    mse = np.add.reduceat((q - y)**2, start) / sizes
    scores = z.mean(axis=1)
    best = np.array([i + np.argmax(scores[i:i+n]) for i, n in zip(start, sizes)])
    selected = np.where(scores[best] > scores[original] + MARGIN, best, original)
    categories = np.array([a["category"] for _, a in rows])
    for category in ("all", "land", "yard", "mill"):
        keep = categories == category if category != "all" else np.ones(len(rows), bool)
        gain = (y[selected]-y[original])[keep]
        print(name, category, len(gain), int((selected != original)[keep].sum()),
              f"{np.sqrt(mse[keep].mean()):.5f}", f"{100*gain.mean():+.3f}", sep="\t")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("data", type=Path)
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    train_rows, valid_rows = [read(args.data, name) for name in ("train", "valid")]
    base = np.loadtxt(args.out / "v9.txt")
    counts = Counter(i for r, _ in train_rows for a in r["actions"] for i in a["cards"] if i)
    ids = sorted(i for i, count in counts.items() if count >= 20)
    inputs = arrays(train_rows, base[:len(train_rows)], ids)
    valid = arrays(valid_rows, base[len(train_rows):], ids)
    print("model\tcategory\tdecisions\tchanges\tvalue_rmse\tgain_pp")
    validate("v9", None, valid, valid_rows)
    for variant in VARIANTS:
        model = train(inputs, train_rows, variant, ids)
        (args.out / f"{variant}.json").write_text(json.dumps(model, allow_nan=False) + "\n")
        validate(variant, model, valid, valid_rows)


if __name__ == "__main__":
    main()
