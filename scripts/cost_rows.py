#!/usr/bin/env python3
"""Ability costs and conditions as the client words them, beside the printed ones.

    target/debug/examples/meta_sweep costs > rows.tsv; scripts/cost_rows.py rows.tsv [--gates]

A row is listed when a word of the printed cost ("sacrifice", "discard", "exert", a mana symbol) is not in the
client's, or the reverse. `--gates`: abilities with a condition the client has no words for.
"""
import collections, json, os, re, sys

here = os.path.dirname(os.path.abspath(__file__))
cards = json.load(open(os.environ.get('CACHE', os.path.join(here, '.scryfall_cache.json'))))
VERBS = ['sacrifice', 'discard', 'exert', 'exile', 'return', 'remove', 'put', 'unattach', 'mill', 'collect', 'forage', 'blight',
         'waterbend', 'life', 'roll', 'reveal', 'untap', 'tap ', 'hand', 'graveyard', 'library', 'counter', 'another', 'untapped']
VERBS = [v for v in VERBS if v not in ('untapped', 'hand')]


def printed(name):
    d = cards.get(name)
    if not isinstance(d, dict):
        return []
    faces = [d.get('oracle_text') or ''] + [f.get('oracle_text') or '' for f in d.get('card_faces', []) if isinstance(f, dict)]
    out = []
    for line in re.sub(r'\([^)]*\)', '', '\n'.join(faces)).split('\n'):
        m = re.match(r'^(?:[^:"]*? — )?([^:"]+): (.+)$', line)
        if m:
            out.append((m[1].lower(), m[2]))
    return out


def shape(cost):
    cost = re.sub(r'\(.*', '', cost.lower()).replace('reveal this card from your hand', '')
    return frozenset([v.strip() for v in VERBS if v in cost] + re.findall(r'\{[^}]+\}', cost))


rows = collections.defaultdict(list)
gates = '--gates' in sys.argv
for line in open(sys.argv[1]):
    name, at, cost, gate, gated, effect = line.rstrip('\n').split('\t')
    if gates:
        if gated and not gate:
            print(name, '::', next((e for _, e in printed(name) if 'only if' in e), '')[:160], '\t', gated[:300])
        continue
    rows[name].append((at, cost, effect))
bad = 0
for name, said in rows.items():
    want = [c for c, _ in printed(name)]
    if not want:
        continue
    shapes = {shape(c) for c in want}
    for at, cost, effect in said:
        if shape(cost) not in shapes and not re.search(r'equip|craft|crew|station', effect.lower()):
            bad += 1
            near = min(want, key=lambda w: len(shape(w) ^ shape(cost)))
            print(f'{name}\t{cost}\t<> {near}')
if not gates:
    print(bad, 'of', sum(map(len, rows.values())), file=sys.stderr)
