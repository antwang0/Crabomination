#!/usr/bin/env python3
"""Read a game corpus (`corpora/<name>/`, made by `bot_ladder --corpus`).

    scripts/corpus.py [-c corpora/NAME] unpack            archives -> target/corpus/NAME (the other commands do it too)
    scripts/corpus.py census                              per card: decks, win %, casts, activations, turns ended holding it payable
    scripts/corpus.py idle "Card" [--zone bf|hand] [--untapped N]   its owner's turns with the card there and unused
    scripts/corpus.py acts "Card" [-n 20]                 every cast / activation of it
    scripts/corpus.py scan unspent|land|upset [-n 20]     turns ended with a payable card; a land held, none played;
                                                          games lost from the furthest ahead
    scripts/corpus.py mistakes [-n 3] [--only NAME]       the play mistakes of `findings/`, counted: how many of how many
                                                          chances, and places. Compares two sets of games: `-c DIR` each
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
    if os.path.isdir(f"{corpus}/traces"):  # straight from `bot_ladder --corpus`, never packed
        return corpus
    out = f"{ROOT}/target/corpus/{os.path.basename(corpus)}"
    for part in ('traces', 'records', 'positions/positions'):
        name = part.split('/')[-1]
        if os.path.exists(f"{corpus}/{part}.tar.xz") and not os.path.isdir(f"{out}/{name}"):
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
ON_OWN = ('Ferocity of the Hunt', 'Predictive Preparations')  # spells that only help their targets
PUMPS = ("Tethermage's Advantage", 'Charge the Sanctum')
HASTE_MODE = '2'  # Hungering Puppetbeast: trample, hexproof, haste
PUMP_ABILITIES = ('Undulating Witness', 'Afterthought Sentry', 'Shatterwing Pegasus')


# What `mistakes` counts, from the findings of the 2026-12-22 corpus (the report's number after the name).
MISTAKES = {
    'loyalty-x': '07.1 a planeswalker ability activated with a meaningless X',
    'pump-early': '06.1 a pump spell cast in the own first main phase, not after blocks',
    'pump-late': 'x65 a pump spell cast on the own turn after combat',
    'pump-ability': '07.3 a pump ability bought on the own turn after combat',
    'gift': '05.1-2 a helpful spell or flying given to an opposing creature',
    'into-deathtouch': '03.1 a creature with 8+ power and toughness attacks into an untapped deathtoucher with 4 or less',
    'surveil-land': "08.2 with five or six lands, a land binned that a hand card is exactly one short of",
    'haste': '08.4 Hungering Puppetbeast activated before combat the turn it came down, haste not picked',
    'flash-main': '06.3 a flash creature cast in the own main phase',
    'land-held': '02.1 an own turn ended with a basic land in hand and none played',
    'mana-unused': '01 an own turn, three or more before the end, with a payable sorcery-speed card kept and nothing cast by the next own turn',
    'died-holding': '01.2 / 09.3 the loser ended its last own turn with a payable sorcery-speed card',
    'cast-before-blocks': '06.2 blocks declared with a spell on the stack',
    'late-ascent': "06.5 Academic Ascent on the opponent's turn after combat damage",
}


def mistakes(corpus, n, only):
    """One pass over the games; `chance` counts the denominator, `hit` a mistake and where."""
    chances, hits = collections.Counter(), collections.defaultdict(list)
    all_games = list(games(corpus))
    # The logs carry no card types: what is ever cast on the opponent's turn is an instant or has flash.
    turn_seat = {(g.name, s.turn): s.active for g in all_games for s in g.snaps}
    quick, creatures = set(), set()
    for g in all_games:
        for a in g.acts:
            if a.kind == 'CastSpell' and turn_seat.get((g.name, a.turn), a.seat) != a.seat:
                quick.add(a.src)
        creatures |= {c.name for s in g.snaps for side in s.seats for c in side.creatures}
    for g in all_games:
        chance = lambda k: chances.update([k])
        hit = lambda k, line, rec=None: hits[k].append(f"{g.name}:{line}" + (f" @{rec}" if rec is not None else ''))
        snaps, i, snap = g.snaps, 0, None
        last_turn = snaps[-1].turn
        used = {(a.seat, a.turn) for a in g.acts if a.kind in USES}
        landed = {(a.seat, a.turn) for a in g.acts if a.kind.startswith('PlayLand')}
        came_down = {}
        for k, a in enumerate(g.acts):
            while i < len(snaps) and snaps[i].line < a.line:
                snap, i = snaps[i], i + 1
            if snap is None:
                continue
            own = snap.active == a.seat
            me, foe = snap.seats[a.seat], snap.seats[1 - a.seat]
            theirs = {c.id for c in foe.creatures}
            aimed = [int(x) for x in re.findall(r'Permanent\(CardId\((\d+)\)\)', a.text.split('  ~~  ')[0])]
            stack = int(re.search(r'stack (\d+)', a.text)[1])
            if a.kind == 'CastSpell':
                came_down[a.src] = a.turn
                if a.src in PUMPS and own:
                    chance('pump-early')
                    if snap.step == 'PreCombatMain':
                        hit('pump-early', a.line, a.rec)
                    chance('pump-late')
                    if snap.step in ('PostCombatMain', 'End'):
                        hit('pump-late', a.line, a.rec)
                if a.src in ON_OWN:
                    chance('gift')
                    if theirs & set(aimed):
                        hit('gift', a.line, a.rec)
                if a.src in quick and a.src in creatures:
                    chance('flash-main')
                    if own and snap.step in ('PreCombatMain', 'PostCombatMain'):
                        hit('flash-main', a.line, a.rec)
                if a.src == 'Academic Ascent':
                    chance('late-ascent')
                    if not own and snap.step in ('CombatDamage', 'EndCombat'):
                        hit('late-ascent', a.line, a.rec)
            elif a.kind == 'ActivateLoyaltyAbility':
                chance('loyalty-x')
                if 'x_value: Some' in a.text:
                    hit('loyalty-x', a.line, a.rec)
            elif a.kind == 'ActivateAbility':
                if a.src == 'Tomik, Orzhov Lawmage' and aimed:
                    chance('gift')
                    if theirs & set(aimed):
                        hit('gift', a.line, a.rec)
                if a.src in PUMP_ABILITIES and own:
                    chance('pump-ability')
                    if snap.step in ('PostCombatMain', 'End'):
                        hit('pump-ability', a.line, a.rec)
            elif a.kind == 'DeclareAttackers':
                small = [c for c in foe.creatures if 'D' in c.kw and 'T' not in c.flags and c.power + c.toughness <= 4]
                sent = {int(x) for x in re.findall(r'attacker: CardId\((\d+)\)', a.text)}
                for c in me.creatures if small else ():
                    if c.power + c.toughness >= 8 and not set('TS') & set(c.flags) and not set('FUM') & set(c.kw):
                        chance('into-deathtouch')
                        if c.id in sent:
                            hit('into-deathtouch', a.line, a.rec)
            elif a.kind == 'DeclareBlockers':
                chance('cast-before-blocks')
                if stack:
                    hit('cast-before-blocks', a.line, a.rec)
            elif a.kind == 'SubmitDecision':
                if m := re.search(r'ScryOrder \{ kept_top: \[(.*?)\], bottom: \[(.*?)\]', a.text):
                    lands = me.lands + sum(c.name in LANDS for c in me.hand)
                    want = any(c.mv == lands + 1 for c in me.hand)
                    ids = lambda t: [a.names.get(int(x)) for x in re.findall(r'\d+', t)]
                    for name in ids(m[1]) + ids(m[2]) if own and lands in (5, 6) and want else ():
                        if name in LANDS:
                            chance('surveil-land')
                            if name in ids(m[2]):
                                hit('surveil-land', a.line, a.rec)
                elif (m := re.search(r'Mode\((\d+)\)', a.text)) and snap.step == 'PreCombatMain' and own:
                    before = [b for b in g.acts[max(0, k - 4):k] if b.kind == 'ActivateAbility' and b.src == 'Hungering Puppetbeast']
                    if before and came_down.get('Hungering Puppetbeast') == a.turn:
                        chance('haste')
                        if m[1] != HASTE_MODE:
                            hit('haste', a.line, a.rec)
        ends = [s for s in snaps if s.step == 'End']
        for s in ends:
            me, seat = s.seats[s.active], s.active
            held = [c.name for c in me.hand if c.payable and c.name not in quick]
            if any(c.name in LANDS for c in me.hand) or (seat, s.turn) in landed:
                chance('land-held')
                if (seat, s.turn) not in landed:
                    hit('land-held', s.line)
            if s.turn <= last_turn - 3 and (held or (seat, s.turn) in used):
                chance('mana-unused')
                if held and not {(seat, s.turn), (seat, s.turn + 1)} & used:
                    hit('mana-unused', s.line)
        if g.winner is not None:
            last = next((s for s in reversed(ends) if s.active != g.winner), None)
            if last and last.turn >= last_turn - 1:
                chance('died-holding')
                if any(c.payable and c.name not in quick for c in last.seats[last.active].hand):
                    hit('died-holding', last.line)
    print(f"{len(all_games)} games\n{'mistake':20}{'made':>7}{'chances':>9}{'rate':>8}   what")
    for k, what in MISTAKES.items():
        if only in (None, k):
            c, h = chances[k], hits[k]
            print(f"{k:20}{len(h):7}{c:9}{100 * len(h) / c if c else 0:7.1f}%   {what}")
            if n and h:
                print(' ' * 6 + ', '.join(h[:n]))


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
    p = sub.add_parser('mistakes')
    p.add_argument('-n', type=int, default=3, help='places to print for each')
    p.add_argument('--only', choices=MISTAKES)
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
        case 'mistakes': mistakes(corpus, a.n, a.only)
        case 'show': show(corpus, a.game, a.line, a.w)


if __name__ == '__main__':
    main()
