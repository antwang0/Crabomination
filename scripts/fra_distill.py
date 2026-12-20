"""Distil FRA search into a shared public-state trunk and an action branch."""
import argparse
import json
from pathlib import Path

import numpy as np


def dataset(path, history=True):
    with path.open() as f:
        rows = sorted((json.loads(line) for line in f), key=lambda r: (r['x'], r['a'], r['v'], r['y']))
    x = np.array([r['x'] for r in rows])
    if not history:
        x[:, 23:] = 0
    y = np.array([[max(r['v']), *r['y']] for r in rows])
    prior = np.array([r['prior'] for r in rows])
    starts = np.cumsum([0] + [len(r['a']) for r in rows])
    a = np.concatenate([r['a'] for r in rows])
    v = np.concatenate([r['v'] for r in rows])
    best = np.array([r['best'] for r in rows]) + starts[:-1]
    return x, y, prior, starts, a, v, best


def sigmoid(x):
    return 1 / (1 + np.exp(-x.clip(-50, 50)))


def forward(p, x, a, idx):
    w, b, h, c, u, d, t, e = p
    z = np.tanh(x @ w + b)
    state = sigmoid(z @ h + c)
    feat = np.column_stack((z[idx], a))
    hidden = np.tanh(feat @ u + d)
    actions = sigmoid(hidden @ t + e)
    return state, actions, z, feat, hidden


def train(data, epochs=20, costly=False):
    x, y, _, starts, a, v, best = data
    rng = np.random.default_rng(27)
    params = []
    for n, m in [(x.shape[1], 32), (32, 8), (32 + a.shape[1], 24), (24, 2)]:
        params.extend([rng.normal(0, np.sqrt(2 / (n + m)), (n, m)), np.zeros(m)])
    mom, var = [[np.zeros_like(q) for q in params] for _ in range(2)]
    step = 0
    sizes = np.diff(starts)
    for _ in range(epochs):
        order = rng.permutation(len(x))
        for start in range(0, len(x), 128):
            roots = order[start:start + 128]
            counts = sizes[roots]
            idx = np.repeat(np.arange(len(roots)), counts)
            offsets = np.cumsum(counts) - counts
            rows = (starts[roots] - offsets)[idx] + np.arange(len(idx))
            state, actions, z, feat, hidden = forward(params, x[roots], a[rows], idx)
            # Soft-label BCE for win probabilities, binary BCE for the
            # chosen action and seven events. Each root has equal weight.
            ds = (state - y[roots]) / len(roots)
            ds[:, 0] *= 4
            da = actions - np.column_stack((v[rows], rows == best[roots[idx]]))
            da[:, 0] *= 5
            da /= (len(roots) * counts[idx, None])
            if costly:
                # Differentiate expected teacher regret under a softmax over
                # the same combined action scores the runtime will use.
                scale = np.array([1., .1])
                logits = (actions @ scale) / .03
                prob = np.exp(logits - np.maximum.reduceat(logits, offsets)[idx])
                prob /= np.add.reduceat(prob, offsets)[idx]
                regret = v[best[roots[idx]]] - v[rows]
                avg = np.add.reduceat(prob * regret, offsets)[idx]
                dr = prob * (regret - avg) / (.03 * len(roots))
                da += 6 * dr[:, None] * actions * (1 - actions) * scale
            w, b, h, c, u, d, t, e = params
            dh = (da @ t.T) * (1 - hidden**2)
            dz = ds @ h.T + np.add.reduceat(dh @ u[:z.shape[1]].T, offsets)
            dz *= 1 - z**2
            grad = [x[roots].T @ dz, dz.sum(0), z.T @ ds, ds.sum(0),
                    feat.T @ dh, dh.sum(0), hidden.T @ da, da.sum(0)]
            step += 1
            for q, g, m, r in zip(params, grad, mom, var):
                m *= .9
                m += .1 * g
                r *= .999
                r += .001 * g**2
                q -= .003 * (m / (1 - .9**step)) / (np.sqrt(r / (1 - .999**step)) + 1e-8)
    return params


def reweight(events, prediction):
    """Mirror the bounded likelihood ratio used at the root in Rust."""
    q = (events.sum(1) + .5) / (events.shape[1] + 1)
    p = prediction.clip(.02, .98)
    log = np.where(events > 0, np.log(p / q)[:, None, :],
                   np.log((1-p) / (1-q))[:, None, :]).sum(2)
    w = np.exp(.25 * log).clip(.5, 2)
    w /= w.sum(1, keepdims=True)
    return (events * w[:, :, None]).sum(1), 1 / (w**2).sum(1)


def evaluate(p, data):
    x, y, prior, starts, a, v, best = data
    idx = np.repeat(np.arange(len(x)), np.diff(starts))
    state, actions, *_ = forward(p, x, a, idx)
    rank = actions[:, 0] + .1 * actions[:, 1]
    picks = np.array([i + rank[i:j].argmax() for i, j in zip(starts, starts[1:])])
    out = dict(roots=len(x), arms=len(v), value_rmse=np.mean((state[:, 0] - y[:, 0])**2)**.5,
               action_rmse=np.mean((actions[:, 0] - v)**2)**.5)
    for name, selected in [('student', picks), ('base', starts[:-1])]:
        out[name + '_agreement'] = np.mean(selected == best)
        out[name + '_regret_pp'] = 100 * np.mean(v[best] - v[selected])
    adjusted, ess = reweight(prior, state[:, 1:])
    out['effective_worlds'] = float(ess.mean())
    out['effective_worlds_p05'] = float(np.quantile(ess, .05))
    for name, pred in [('sampled', prior.mean(1)), ('learned', state[:, 1:]), ('reweighted', adjusted)]:
        loss = (pred - y[:, 1:])**2
        out[name + '_brier'] = loss.mean(0).tolist()
        out[name + '_mean'] = loss.mean()
        for side, mask in [('low', x[:, -1] <= np.log(16)/10), ('high', x[:, -1] > np.log(16)/10)]:
            if mask.any() and x[:, -1].any():
                out[name + '_' + side] = [int(sum(mask)), loss[mask].mean()]
        bins = np.minimum(9, (pred * 10).astype(int))
        out[name + '_ece'] = sum(np.abs(((pred - y[:, 1:]) * (bins == i)).mean(0)).mean()
                                 for i in range(10))
    return out


def run(folder, epochs, costly=False):
    results = {}
    for history in ([True] if costly else [False, True]):
        train_set = dataset(folder / 'train.jsonl', history)
        p = train(train_set, epochs, costly)
        test = dataset(folder / 'test.jsonl', history)
        name = 'costly' if costly else ('history' if history else 'board')
        results[name] = evaluate(p, test)
        results[name]['train_roots'] = len(train_set[0])
        model = {k: dict(w=w.tolist(), b=b.tolist())
                 for k, w, b in zip(('state', 'head', 'arm', 'out'), p[::2], p[1::2])}
        (folder / f'{name}.json').write_text(json.dumps(model, allow_nan=False))
    (folder / ('costly-metrics.json' if costly else 'metrics.json')).write_text(json.dumps(results, indent=2, allow_nan=False))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('folder', type=Path)
    parser.add_argument('--epochs', type=int, default=20)
    parser.add_argument('--costly', action='store_true')
    args = parser.parse_args()
    run(args.folder, args.epochs, args.costly)
