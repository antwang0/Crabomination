"""x70: each pilot's share of its games, and one-ply's less the client's, the opponent as the unit.
read.py ROUND..., a round being OPPONENTS-SEED (40-7001 120-7103); several are pooled and shown apart."""
import csv, os, sys

def rows(pilot, rnd):
    """Opponent number to (wins, losses) over the five lists; the field is the same for every pilot."""
    path = f'.ladder/x70/{pilot}-{rnd}.tsv'
    if not os.path.exists(path):
        return {}
    with open(path) as f:
        body = list(csv.reader(f, delimiter='\t'))[1:]
    return {(rnd, i, r[0]): (sum(map(int, r[1::2])), sum(map(int, r[2::2]))) for i, r in enumerate(body)}

def mean(xs):
    m = sum(xs) / len(xs)
    sd = (sum((x - m) ** 2 for x in xs) / (len(xs) - 1)) ** .5
    return m, 1.96 * sd / len(xs) ** .5

share = lambda wl: 100 * wl[0] / sum(wl)
rounds = sys.argv[1:]
for part in [[r] for r in rounds] + ([rounds] if len(rounds) > 1 else []):
    print('round', ' + '.join(part))
    base = {k: v for r in part for k, v in rows('client', r).items()}
    for pilot in ('client', 'one-ply', 'reserve'):
        got = {k: v for r in part for k, v in rows(pilot, r).items() if sum(v)}
        if len(got) < 2:
            continue
        m, h = mean([share(v) for v in got.values()])
        line = f'  {pilot:8} {m:6.2f} +- {h:4.2f}  {sum(v[0] for v in got.values())}-{sum(v[1] for v in got.values())}'
        both = [k for k in got if sum(base.get(k, (0, 0)))]
        if pilot != 'client' and len(both) > 1:
            assert len(both) == len(got), 'the fields differ'
            d, h = mean([share(got[k]) - share(base[k]) for k in both])
            line += f'   less the client {d:+6.2f} +- {h:4.2f}'
        print(line)
