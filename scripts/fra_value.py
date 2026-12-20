"""Train and evaluate opt-in residual FRA value heads on game-disjoint splits."""
import argparse
from dataclasses import dataclass
import json
from pathlib import Path

import numpy as np

from fra_hidden import EVENTS, paired

PUBLIC = 18
FORECASTS = (*EVENTS, "land_after_draw", "four_plus_creature")
WIDTH = PUBLIC + len(FORECASTS)
WINDOWS = ("main", "combat", "response")


@dataclass
class Data:
    game: np.ndarray
    window: np.ndarray
    x: np.ndarray
    y: np.ndarray
    events: np.ndarray


def load(path, seen):
    with path.open() as stream:
        rows = [json.loads(line) for line in stream]
    ids = {(r["game"], r["turn"], r["window"]) for r in rows}
    games = {r["game"] for r in rows}
    if not rows or len(ids) != len(rows) or games & seen:
        raise ValueError(f"Empty, duplicate or shared observations in {path}")
    data = Data(*(np.array([r[k] for r in rows]) for k in ("game", "window", "x", "y", "events")))
    if (data.x.shape != (len(rows), WIDTH) or data.events.shape != (len(rows), len(FORECASTS))
            or not np.isfinite(data.x).all() or not np.isin(data.y, [0, .5, 1]).all()
            or not np.isin(data.window, range(3)).all() or not np.isin(data.x[:, PUBLIC:], np.arange(9)/8).all()
            or not ((0 <= data.x[:, 0]) & (data.x[:, 0] <= 1)).all()):
        raise ValueError(f"Invalid value row in {path}")
    seen.update(games)
    print(path.stem, len(games), "games", len(rows), "positions", np.bincount(data.window))
    return data


def adjust(base, delta):
    b = np.clip(base, 1e-5, 1-1e-5)
    return 1/(1+(1-b)/b*np.exp(-np.clip(delta, -.75, .75)))


def predict(model, x):
    h = np.tanh(x @ np.asarray(model["hidden"]).T + model["bias"])
    return adjust(x[:, 0], h @ model["out"] + model["intercept"])


def fit(train, valid, belief, seed):
    # No true hand or event labels enter the feature or loss calculation.
    n = WIDTH if belief else PUBLIC
    mu = train.x[:, :n].mean(0)
    scale = np.maximum(train.x[:, :n].std(0), .15)
    x, z = [(d.x[:, :n]-mu)/scale for d in (train, valid)]
    rng = np.random.default_rng(seed)
    params = [rng.normal(0, .14, (n, 16)), np.zeros(16), np.zeros(16), np.zeros(1)]
    m, v = [[np.zeros_like(a) for a in params] for _ in range(2)]
    best, best_epoch, t = np.inf, 0, 0
    for epoch in range(1, 21):
        order = rng.permutation(len(x))
        for start in range(0, len(x), 1024):
            t += 1
            i = order[start:start+1024]
            w, bias, out, c = params
            h = np.tanh(x[i] @ w + bias)
            # Bernoulli loss with a fixed V9 logit offset. The inference cap
            # is applied when selecting the epoch and at deployment.
            base = np.clip(train.x[i, 0], 1e-5, 1-1e-5)
            p = 1/(1+(1-base)/base*np.exp(-h @ out - c))
            e = (p-train.y[i])/len(i)
            delta = e[:, None]*out*(1-h*h)
            gradients = (x[i].T @ delta, delta.sum(0), h.T @ e, e.sum(keepdims=True))
            for a, grad, u, s in zip(params, gradients, m, v):
                u *= .9
                u += .1*grad
                s *= .999
                s += .001*grad*grad
                a *= .9997
                a -= .003*(u/(1-.9**t))/(np.sqrt(s/(1-.999**t))+1e-8)
        pred = adjust(valid.x[:, 0], np.tanh(z @ w + bias) @ out + c)
        loss = np.mean((pred-valid.y)**2)
        if loss < best:
            best, best_epoch = loss, epoch
            # Fold training normalization into the deployed weights.
            raw = w/scale[:, None]
            saved = (np.pad(raw, ((0, WIDTH-n), (0, 0))), bias-mu @ raw, out.copy(), c.item())
        if epoch-best_epoch >= 4:
            break
    print("belief" if belief else "board", seed, "selected epoch", best_epoch, "validation Brier", best)
    return saved


def build(train, valid, belief):
    runs = [fit(train, valid, belief, seed) for seed in (43, 97, 151)]
    w, b, a, c = zip(*runs)
    model = dict(version=1, deals=8, belief=belief, hidden=np.hstack(w).T.tolist(),
                 bias=np.concatenate(b).tolist(), out=(np.concatenate(a)/len(runs)).tolist(),
                 intercept=float(np.mean(c)))
    probe = train.x[np.argmax(train.x[:, PUBLIC:].sum(1))]
    model.update(probe=probe.tolist(), expected=predict(model, probe[None, :]).item())
    return model


def evaluate(split, data, models, scores, events):
    preds = {"v9": data.x[:, 0], **{k: predict(m, data.x) for k, m in models.items()}}
    for window in ("all", *WINDOWS):
        keep = np.ones(len(data.y), bool) if window == "all" else data.window == WINDOWS.index(window)
        games, y = data.game[keep], data.y[keep]
        if len(set(games)) < 2:
            raise ValueError(f"Insufficient {split} {window} coverage")
        errors = {k: (p[keep]-y)**2 for k, p in preds.items()}
        for k, error in errors.items():
            p = np.clip(preds[k][keep], 1e-6, 1-1e-6)
            ll = -np.mean(y*np.log(p)+(1-y)*np.log1p(-p))
            numbers = [error.mean(), ll]
            for reference in ("v9", "board"):
                diff = error-errors[reference]
                numbers.extend([diff.mean(), paired(diff, games)])
            print(split, window, k, len(y), *(f"{x:.7f}" for x in numbers), sep="\t", file=scores)
        for j, name in enumerate(FORECASTS):
            forecast = data.x[keep, PUBLIC+j]
            actual = data.events[keep, j].astype(float)
            print(split, window, name, len(y), forecast.mean(), actual.mean(),
                  ((forecast-actual)**2).mean(), sep="\t", file=events)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    d = parser.parse_args().folder
    seen = set()
    train, valid = [load(d/f"{s}.jsonl", seen) for s in ("train", "valid")]
    models = {}
    for name in ("board", "belief"):
        models[name] = build(train, valid, name == "belief")
        (d/f"{name}.json").write_text(json.dumps(models[name], allow_nan=False)+"\n")
    with (d/"values.tsv").open("w") as scores, (d/"events.tsv").open("w") as events:
        print("split window model rows brier log_loss delta_v9 half95_v9 delta_board half95_board".replace(" ", "\t"), file=scores)
        print("split window event rows forecast observed brier".replace(" ", "\t"), file=events)
        for split in ("test", "client"):
            evaluate(split, load(d/f"{split}.jsonl", seen), models, scores, events)


if __name__ == "__main__":
    main()
