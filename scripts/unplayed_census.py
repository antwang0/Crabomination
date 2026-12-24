#!/usr/bin/env python3
"""Cards pod bots never play, over many fixed groups.

    scripts/unplayed_census.py BIN SEED GROUPS GAMES [--seats 4] [--jobs 3] [--min 3]

Each group is SEATS random target decks played GAMES times with `--card-census`;
a card is listed when at least `--min` groups never played it, by the share of its
expected seatings (its deck count over the pool's). A card of a deck is drawn by some seat in most of 40 games, so a row
is a cost the bot can't weigh or an action it never offers. "never activated" /
"never triggered" lines are pooled the same way with `--dead`.
"""
import argparse, collections, os, random, re, subprocess, unicodedata
from concurrent.futures import ThreadPoolExecutor

ap = argparse.ArgumentParser()
ap.add_argument('bin'); ap.add_argument('seed', type=int); ap.add_argument('groups', type=int); ap.add_argument('games', type=int)
ap.add_argument('--seats', type=int, default=4); ap.add_argument('--jobs', type=int, default=3)
ap.add_argument('--min', type=int, default=3); ap.add_argument('--dead', action='store_true')
a = ap.parse_args()
probe = subprocess.run([a.bin, '--commander', '--pod-decks', '99999,1', '--games', '1'], capture_output=True, text=True)
total = int(re.findall(r'1\.\.=(\d+)', probe.stdout + probe.stderr)[-1])
rng = random.Random(a.seed)
work = [(rng.sample(range(1, total + 1), a.seats), a.seed + g) for g in range(a.groups)]


def run(job):
    decks, seed = job
    out = subprocess.run([a.bin, '--commander', '--pod-decks', ','.join(map(str, decks)), '--games', str(a.games), '--seed',
                          str(seed), '--threads', '1', '--card-census'], capture_output=True, text=True, timeout=900).stdout
    never = {m for m in re.findall(r'^      (?:land |spell) (.+)$', out, re.M)}
    dead = set(re.findall(r'^      (never activated: .+|never triggered: .+|trigger never fired: .+)$', out, re.M))
    return decks, never, dead


# How many target decks hold each factory: the expected seatings, since the report
# names only what went unplayed.
decks_src = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'crabomination/src/pod/decks.rs')).read()
held = collections.Counter(re.findall(r'\b([a-z][a-z0-9_]+)\b', decks_src))
snake = lambda n: re.sub(r'[^a-z0-9]+', '_', unicodedata.normalize('NFKD', n.split(' // ')[0]).encode('ascii', 'ignore').decode().lower().replace("'", '').replace(',', '')).strip('_')
unplayed, dead_n = collections.Counter(), collections.Counter()
with ThreadPoolExecutor(a.jobs) as ex:
    for decks, never, dead in ex.map(run, work):
        for c in never:
            unplayed[c] += 1
        for d in dead:
            dead_n[d] += 1
rows = []
for c, n in unplayed.items():
    seatings = held[snake(c)] * a.seats * a.groups / total
    if n >= a.min and seatings:
        rows.append((n / seatings, n, round(seatings, 1), c))
for r, n, e, c in sorted(rows, reverse=True):
    if r >= 0.5:
        print(f'{r:.2f}', n, e, c, sep='\t')
if a.dead:
    for d, n in dead_n.most_common():
        if n >= a.min:
            print('DEAD', n, d, sep='\t')
