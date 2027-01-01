# join.py SEED OUT: the twelve decks of a cell, as the paired line of a whole cell. Fails while one is missing.
import json, os, sys
s, out = sys.argv[1:]
fs = [f'.ladder/x69/decks/{s}-{i}.jsonl' for i in range(12)]
if not all(map(os.path.exists, fs)): sys.exit(1)
v = []
for i, f in enumerate(fs):
    r = [x for x in map(json.loads, open(f)) if 'pair' in x]
    assert [x['pair'] for x in r] == list(range(len(r))) and 0 < len(r) <= 5 and all(x['arch'] == i for x in r), f
    v += [x['score'] for x in r]
a, b, n = v.count(1), v.count(-1), len(v)
p = (a - b) / n
h = 1.96 * 50 * ((sum(x * x for x in v) / n - p * p) / n) ** .5
m = 50 + 50 * p
open(out, 'w').write(f'paired: {n} pairs \u2014 {a} A-sweeps, {b} B-sweeps, {n - a - b} splits\n        A win%  {m:.1f}%  [{m - h:.1f}%, {m + h:.1f}%]  (\u00b1{h:.2f} pts)\n')
