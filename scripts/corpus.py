#!/usr/bin/env python3
"""Read a game corpus (`corpora/<name>/`, made by `bot_ladder --corpus`).

    scripts/corpus.py [-c corpora/NAME] unpack            archives -> target/corpus/NAME (the other commands do it too)
    scripts/corpus.py census                              per card: decks, win %, casts, activations, turns ended holding it payable
    scripts/corpus.py idle "Card" [--zone bf|hand] [--untapped N]   its owner's turns with the card there and unused
    scripts/corpus.py acts "Card" [-n 20]                 every cast / activation of it
    scripts/corpus.py scan unspent|land|upset [-n 20]     turns ended with a payable card; a land held, none played;
                                                          games lost from the furthest ahead
    scripts/corpus.py show GAME LINE [-w 20]              the log around a line, each action with its replay line

A place is written `g0012:345`, the text log's line. `show` adds `@N` to each action: the number for
`bot_ladder --replay target/corpus/NAME/records/g0012.jsonl --at N` (the board before that action).

As a library: `from corpus import games`; `for g in games(): g.snaps, g.acts, g.winner, g.decks`.
"""
import argparse
import collections
import csv
import json
import os
import re
import tarfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ACT = re.compile(r'^\s*\d+\. p(\d) (\w+)(.*?)\s+~~\s+T(\d+) (\w+) \| life (-?\d+)/(-?\d+) ')
SIDE = re.compile(r'life (-?\d+) lands (\d+)/(\d+) hand \[(.*?)\] crt \[(.*?)\](?: gy \[.*?\])?(?: oth \[.*?\])?$')
CRT = re.compile(r'^(\d+)=(.*?) (-?\d+)/(-?\d+)(?: ([TSAB]+))?(?: k:(\S+))?(?: c:(\S+))?$')
USES = ('CastSpell', 'CastFlashback', 'CastPrepareSpell', 'CastSpellKicked', 'ActivateAbility', 'ActivateLoyaltyAbility', 'Landcycle')

Card = collections.namedtuple('Card', 'name mv payable')
Creature = collections.namedtuple('Creature', 'id name power toughness flags kw')
Side = collections.namedtuple('Side', 'life lands untapped hand creatures')
Snap = collections.namedtuple('Snap', 'line turn step active seats')
# `turn`, `step` and `life` are after the action; `rec` is its line for `--replay --at`.
Act = collections.namedtuple('Act', 'line rec seat kind src names turn step life text')


def names_in(text):
    return {int(i): n for i, n in re.findall(r'(\d+)=((?:[^,]|, (?!\d+=))+)', text)}


def side(text):
    m = SIDE.match(text)
    hand = [Card(n, int(mv.rstrip('*')), mv.endswith('*')) for n, _, mv in (h.rpartition(':') for h in m[4].split('; ') if h)]
    crt = [Creature(int(c[1]), c[2], int(c[3]), int(c[4]), c[5] or '', c[6] or '') for c in map(CRT.match, filter(None, m[5].split('; '))) if c]
    return Side(int(m[1]), int(m[2]), int(m[3]), hand, crt)


class Game:
    def __init__(self, folder, row):
        self.name, self.row = row['game'], row
        self.winner = None if row['winner_seat'] == '-' else int(row['winner_seat'])
        self.decks = (int(row['deck0']), int(row['deck1']))
        self.path = f"{folder}/traces/{self.name}.txt"
        self.record = f"{folder}/records/{self.name}.jsonl"
        self.lines = open(self.path).read().splitlines()
        with open(self.record) as f:
            next(f)  # the starting state
            recs = iter([k for k, l in enumerate(f) if l.startswith('{"action"') and '"outcome":"accepted"' in l])
        self.start, self.snaps, self.acts = {0: {}, 1: {}}, [], []
        for ln, l in enumerate(self.lines, 1):
            if l.startswith('# snap'):
                head, a, b = re.split(r' \|\| p\d ', l)
                _, _, t, step, _, p = head.split()
                self.snaps.append(Snap(ln, int(t[1:]), step, int(p[1:]), (side(a), side(b))))
            elif l.startswith('# start p'):
                self.start[int(l[9])].update(names_in(l.split(': ', 1)[1]) if ': ' in l else {})
            elif m := ACT.match(l):
                got = re.search(r'\[([^\[\]]*)\]\s*$', m[3])
                names = names_in(got[1]) if got else {}
                sid = re.search(r'(?:card_id|creature_id): CardId\((\d+)\)', m[3]) or re.match(r'\(CardId\((\d+)\)\)', m[3])
                self.acts.append(Act(ln, next(recs), int(m[1]), m[2], names.get(int(sid[1])) if sid else None, names,
                                     int(m[4]), m[5], (int(m[6]), int(m[7])), l.strip()))
        assert next(recs, None) is None, f"{self.name}: the log and the record disagree"


def unpack(corpus):
    out = f"{ROOT}/target/corpus/{os.path.basename(corpus)}"
    for part in ('traces', 'records'):
        if not os.path.isdir(f"{out}/{part}"):
            os.makedirs(out, exist_ok=True)
            with tarfile.open(f"{corpus}/{part}.tar.xz") as t:
                t.extractall(out, filter='data')
    return out


def default_corpus():
    return max((e.path for e in os.scandir(f"{ROOT}/corpora") if e.is_dir()), key=lambda p: p[-10:])


def games(corpus=None):
    corpus = (corpus or default_corpus()).rstrip('/')
    out = unpack(corpus)
    for row in csv.DictReader(open(f"{corpus}/games.tsv"), delimiter='\t'):
        yield Game(out, row)


def census(corpus):
    C = collections.defaultdict(collections.Counter)
    for g in games(corpus):
        for p in (0, 1):
            for n in set(g.start[p].values()):
                C[n]['games'] += 1
                C[n]['won'] += g.winner == p
        for a in g.acts:
            if a.kind in USES and a.src:
                C[a.src]['cast' if a.kind.startswith('Cast') else 'activated'] += 1
        for s in g.snaps:
            if s.step == 'End':
                for n in {c.name for c in s.seats[s.active].hand if c.payable}:
                    C[n]['held'] += 1
    print(f"{'card':36}{'games':>7}{'win %':>7}{'cast':>7}{'activ.':>7}{'held payable at end of own turn':>33}")
    for n, c in sorted(C.items(), key=lambda kv: -kv[1]['games']):
        if c['games']:
            print(f"{n[:35]:36}{c['games']:7}{100 * c['won'] / c['games']:7.1f}{c['cast']:7}{c['activated']:7}{c['held']:33}")


def idle(corpus, card, zone, untapped, n):
    idle, used, where = 0, 0, []
    for g in games(corpus):
        use = {(a.seat, a.turn) for a in g.acts if a.src == card and a.kind in USES}
        seen = {}
        for s in g.snaps:
            me = s.seats[s.active]
            here = any(c.name == card and c.payable for c in me.hand) if zone == 'hand' else any(c.name == card and 'T' not in c.flags for c in me.creatures)
            if s.step in ('PreCombatMain', 'PostCombatMain', 'End') and here and me.untapped >= untapped:
                seen.setdefault((s.active, s.turn), s.line)
        for k, ln in seen.items():
            if k in use:
                used += 1
            else:
                idle += 1
                where.append(f"{g.name}:{ln}")
    print(f"{card} in {zone}: unused on {idle} of its owner's turns, used on {used}")
    print(*where[:n])


def acts(corpus, card, n):
    hits = [(g, a) for g in games(corpus) for a in g.acts if a.src == card and a.kind in USES]
    print(len(hits), 'uses')
    for g, a in hits[:n]:
        print(f"{g.name}:{a.line} @{a.rec} {a.text[:230]}")


def scan(corpus, what, n):
    hits, turns = [], 0
    for g in games(corpus):
        if what == 'upset':
            if g.winner is not None:
                lose = 1 - g.winner
                lead = lambda s: (s.seats[lose].life - s.seats[1 - lose].life
                                  + sum(c.power + c.toughness for c in s.seats[lose].creatures) - sum(c.power + c.toughness for c in s.seats[1 - lose].creatures))
                best = max((s for s in g.snaps if s.step == 'End'), key=lead)
                hits.append((-lead(best), f"{g.name}:{best.line} seat {lose} lost after leading by {lead(best)} (life + creature stats) on turn {best.turn} of {g.row['turns']}"))
            continue
        lands = {(a.seat, a.turn) for a in g.acts if a.kind == 'PlayLand'}
        for s in g.snaps:
            if s.step != 'End':
                continue
            turns += 1
            me = s.seats[s.active]
            held = [c.name for c in me.hand if (c.payable if what == 'unspent' else c.mv == 0 and c.name in LANDS)]
            if held and (what == 'unspent' or (s.active, s.turn) not in lands):
                hits.append((0, f"{g.name}:{s.line} seat {s.active} turn {s.turn}, {me.untapped}/{me.lands} lands untapped: {', '.join(held)}"))
    print(f"{len(hits)} {what}" + (f" of {turns} turns" if turns else ' games, worst first'))
    print(*(h for _, h in sorted(hits, key=lambda h: h[0])[:n]), sep='\n')


LANDS = {'Plains', 'Island', 'Swamp', 'Mountain', 'Forest'}


def show(corpus, name, line, width):
    g = next(g for g in games(corpus) if g.name == name)
    rec = {a.line: a.rec for a in g.acts}
    for ln in range(max(1, line - width), min(len(g.lines), line + width) + 1):
        print(f"{'>' if ln == line else ' '}{ln:5} {'@' + str(rec[ln]) if ln in rec else '':>6} {g.lines[ln - 1].strip()}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('-c', '--corpus', default=default_corpus())
    sub = ap.add_subparsers(dest='cmd', required=True)
    sub.add_parser('unpack')
    sub.add_parser('census')
    p = sub.add_parser('idle')
    p.add_argument('card')
    p.add_argument('--zone', choices=('bf', 'hand'), default='bf')
    p.add_argument('--untapped', type=int, default=0)
    p.add_argument('-n', type=int, default=15)
    p = sub.add_parser('acts')
    p.add_argument('card')
    p.add_argument('-n', type=int, default=20)
    p = sub.add_parser('scan')
    p.add_argument('what', choices=('unspent', 'land', 'upset'))
    p.add_argument('-n', type=int, default=20)
    p = sub.add_parser('show')
    p.add_argument('game')
    p.add_argument('line', type=int)
    p.add_argument('-w', type=int, default=20)
    a = ap.parse_args()
    corpus = a.corpus.rstrip('/')
    match a.cmd:
        case 'unpack': print(unpack(corpus))
        case 'census': census(corpus)
        case 'idle': idle(corpus, a.card, a.zone, a.untapped, a.n)
        case 'acts': acts(corpus, a.card, a.n)
        case 'scan': scan(corpus, a.what, a.n)
        case 'show': show(corpus, a.game, a.line, a.w)


if __name__ == '__main__':
    main()
