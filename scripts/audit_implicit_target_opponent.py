#!/usr/bin/env python3
"""Cards whose oracle says "target opponent" but whose only player slot is implicit.

A bare `Selector::Player(PlayerRef::Target(n))` (or `HandSizeOf(Target(n))`, …)
gets `IMPLICIT_PLAYER_TARGET` from `effect/query.rs` — any player, the caster
included. "Target opponent" needs an explicit `OpponentPlayer` slot
(`target_filtered(R::OpponentPlayer)` or `ApplyToTargets { filter: OpponentPlayer }`).
`--pod` keeps only cards seated in a pod deck, ranked by seat count. `--gate`
exits 1 on any row outside `REVIEWED` (the hundred-seventy-fifth took it to 0;
multi-slot bodies take `declare_target_opponent_slot(n)`).
"""
import collections, re, sys

import printed_name
GATE = '--gate' in sys.argv
sys.argv, POD = [a for a in sys.argv if a not in ('--pod', '--gate')], '--pod' in sys.argv
# Read, not a gap: the slot is opponent-filtered inside a shared helper.
REVIEWED = {
    'Keeper of the Flame': "exo.rs's keeper() wraps it in TargetPlayerThen { OpponentTallyDiffers }",
}
src = open('scripts/audit_target_opponent.py').read().split("rows = []")[0]
exec(src)
rows, seen = [], set()
for p in root.rglob('*.rs'):
    s = p.read_text()
    for mm in fn_re.finditer(s):
        body = body_of(s, mm.start())
        m = printed_name.match(mm.group(1), body, name_re)
        if not m:
            continue
        nm = m.group(1)
        e = sc.get(nm) or next((v for k, v in sc.items() if k.split(' // ')[0] == nm), None)
        if not isinstance(e, dict) or nm in seen:
            continue
        seen.add(nm)
        if 'target opponent' not in PAREN.sub('', oracle(e)).lower():
            continue
        if re.search(r'OpponentPlayer|TargetOpponent|on_target_opponent|declare_target_opponent|TargetPlayerThen|target_opponent\(\)|Player\.and\((R|SelectionRequirement)::ControlledByOpponent\)', body):
            continue
        if re.search(r'PlayerRef::Target\(|PR::Target\(', body) and nm not in REVIEWED:
            rows.append((nm, mm.group(1), str(p).split('sets/')[-1]))
if POD:
    decks = open('crabomination/src/pod/decks.rs').read()
    seats = collections.Counter()
    for m in re.finditer(r'&\[CardFactory\]\s*=\s*&\[(.*?)\];', decks, re.S):
        seats.update(re.findall(r'[a-z_][a-z0-9_]*', re.sub(r'//[^\n]*', '', m.group(1))))
    rows = sorted((r for r in rows if seats[r[1]]), key=lambda r: -seats[r[1]])
    print(f"{len(rows)} seated cards print \"target opponent\" over an implicit any-player slot\n")
    for nm, ident, f in rows:
        print(f"- {seats[ident]:4} {nm}  [{f}::{ident}]")
else:
    rows.sort()
    print(f"{len(rows)} cards print \"target opponent\" over an implicit any-player slot\n")
    for nm, ident, f in rows:
        print(f"- {nm}  [{f}::{ident}]")
if GATE and rows:
    sys.exit(1)
