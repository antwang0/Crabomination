"""Validate and compare the FRA modal targeting and reservation experiments."""
import ast
import csv
import json
import re

import numpy as np
from fra_card_eval import ranks
from fra_instant_audit import (ROOT, SEARCH, grouped_rank, load, mean_by_card,
                               rho, trace_game)
from fra_search_report import field, ci

OUT = SEARCH / 'reserve'


def write(name, header, rows):
    with (OUT / f'{name}.tsv').open('w') as f:
        writer = csv.writer(f, delimiter='\t', lineterminator='\n')
        writer.writerow(header.split())
        writer.writerows(rows)


def check_swaps(reference, other, subset=False):
    if not reference.keys() <= other.keys() or (not subset and reference.keys() != other.keys()):
        raise ValueError('Mismatched deck or card coverage')
    for k, v in reference.items():
        if v[:-1] != other[k][:-1]:
            raise ValueError(f'Different colour pair, cut or mana gap at {k}')


def rank_samples(arms, keys, names, gih, draws=3000):
    # Repeat the original deck weighting scheme with the same weights for
    # each pilot. A shared deck is a single cluster across all swaps on it.
    decks = sorted({j for _, j in keys})
    weights = np.random.default_rng(4831).exponential(size=(draws, len(decks)))
    target = ranks(gih)
    target -= target.mean()
    out = {}
    for arm, data in arms.items():
        raw = {k: data[k][-1] for k in keys}
        x = np.array([[raw.get((n, j), np.nan) for n in names] for j in decks])
        samples = (weights @ np.nan_to_num(x)) / (weights @ np.isfinite(x).astype(float))
        r = grouped_rank(samples)
        r -= r.mean(1, keepdims=True)
        corrs = r @ target / (np.linalg.norm(r, axis=1) * np.linalg.norm(target))
        out[arm] = rho(mean_by_card(raw, names), gih), corrs
    return out


def bounds(x):
    return np.quantile(x, [.025, .975]).round(4).tolist()


def ratings():
    cards = {c['name']: c for c in json.JSONDecoder().raw_decode(
        (ROOT / 'fra_pool_report.html').read_text().split('const DATA = ')[1])[0]['cards']
        if c['types'] == 'Instant' and c['gih'] is not None}
    names = sorted(cards)
    gih = [cards[n]['gih'] for n in names]
    old = load(SEARCH / 'search-repeat', cards)
    arms = {k: load(OUT / k, cards) for k in ('control', 'menu', 'reserve')}
    base = arms['menu']
    for arm in arms.values():
        check_swaps(base, arm)
    check_swaps(old, base, subset=True)
    if len(names) != 23 or any(sum(c == n for c, j in base) != 64 for n in names):
        raise ValueError('Expected 64 decks per rated card')
    if len(old) != 645:
        raise ValueError('Incomplete archived comparison')
    metrics, deltas, detail = [], [], []
    for scope, pilots, keys in [('full', arms, base.keys()),
                               ('previous', {'original': old, **arms}, old.keys()),
                               ('additional', arms, base.keys() - old.keys())]:
        result = rank_samples(pilots, keys, names, gih)
        for arm, (r, samples) in result.items():
            metrics.append([scope, arm, len(keys), len({j for _, j in keys}), r, *bounds(samples)])
        for a, b in [('reserve', 'menu'), ('menu', 'control'), ('menu', 'original')]:
            if b in result:
                x, y = result[a], result[b]
                deltas.append([scope, a, b, round(x[0]-y[0], 4), *bounds(x[1]-y[1])])
    for n, rank in zip(names, 23-ranks(gih)):
        keys = sorted(k for k in base if k[0] == n)
        c, m, r = [np.array([a[k][-1] for k in keys]) for a in arms.values()]
        detail.append([n, len(keys), round(cards[n]['gih'], 2), rank, *ci(c), *ci(m), *ci(r),
                       *ci(r-m), sum(r != m)])
    write('correlations', 'sample pilot swaps unique_decks rho deck_low deck_high', metrics)
    write('deltas', 'sample pilot reference delta_rho deck_low deck_high', deltas)
    write('cards', 'name decks GIH GIH_rank control_pp control95 menu_pp menu95 reserve_pp reserve95 change_pp change95 changed_swaps', detail)


def games():
    labels, baseline = field('n3')
    results = {'original': baseline}
    for arm in ['menu', 'reserve']:
        opp, scores = field('reserve/' + arm)
        if labels != opp or scores.keys() != baseline.keys():
            raise ValueError('Mismatched gauntlet')
        results[arm] = scores
    rows = []
    for name in ['all', *baseline]:
        x, y, z = [np.mean(list(items.values()), 0) if name == 'all' else items[name]
                   for items in results.values()]
        rows.append([name, x.mean(), y.mean(), z.mean(), *ci(y-x), *ci(z-y)])
    write('games', 'deck original_pct menu_pct reserve_pct menu_minus_original half95 reserve_minus_menu half95_extra', rows)


def timing():
    counts = []
    for kind in ['reserve', 'traces-reserve', 'reserve-ratings']:
        log = (OUT / f'{kind}.log').read_text()
        match = re.search(r'^reserve .* (\[.*\])$', log, re.M)
        if not match:
            raise ValueError(f'Incomplete reserve log for {kind}')
        counts.append([kind, *ast.literal_eval(match[1])])
    write('decisions', 'sample extended to_hold to_spend incomplete', counts)


def traces():
    rows, groups = [], []
    idx = np.random.default_rng(4001).integers(60, size=(5000, 60))
    rates = {}
    for name, folder in [('original', SEARCH/'audit/one-ply'), ('menu', OUT/'traces-menu'),
                         ('reserve', OUT/'traces-reserve')]:
        files = sorted(folder.glob('*.txt'))
        keys = [p.stem.rsplit('_', 1)[0] for p in files]
        if len(keys) != 120 or len(set(keys)) != 120 or (groups and groups != keys):
            raise ValueError('Unpaired traces')
        groups = keys
        observations = np.array([trace_game(p) for p in files])
        if not all(keys[i].split('_')[0] == keys[i+1].split('_')[0] for i in range(0, 120, 2)):
            raise ValueError("Missing seat pair")
        samples = observations.reshape(60, 2, 5).sum(1)[idx].sum(1)
        rates[name] = 100 * samples[:, 3] / samples[:, 2]
        v = observations.sum(0)
        rows.append([name, len(files), *v, round(100*v[3]/v[2], 2)])
    write('hold-change', 'pilot reference change_pp low high',
          [[rows[i][0], rows[i-1][0], round(rows[i][-1]-rows[i-1][-1], 2),
            *bounds(rates[rows[i][0]] - rates[rows[i-1][0]])] for i in (1, 2)])
    write('timing', 'pilot games seen_games casts transitions held used_after_hold held_pct', rows)


def labels():
    rows = []
    for path in (SEARCH/'train.jsonl', OUT/'train.jsonl', OUT/'test.jsonl'):
        with path.open() as f:
            y = np.array([json.loads(line)['y'][2] for line in f])
        rows.append([path.parent.name, path.stem, len(y), int(y.sum()), round(y.mean()*100, 4)])
    write('labels', 'run split decisions positive_counter pct', rows)


if __name__ == '__main__':
    games()
    labels()
    traces()
    timing()
    ratings()
