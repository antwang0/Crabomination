#!/usr/bin/env python3
"""Cards whose oracle says "target opponent" but whose body hits each opponent.

The reverse of `audit_each_opponent.py`: a single-opponent clause coded as a
fan-out is invisible in two-player games and wrong in every pod. Lists the
cards whose printed text names a target opponent while the body reaches
`EachOpponent` and never an opponent target (`OpponentPlayer`, a player
`Target(..)` slot).

`--gate`: exit 1 on a row not in `READ`.

`--picked`: the sibling class — the body reaches `HostileOpponent` (the
engine's pick, so ward / hexproof / shroud never apply) instead of a target.
"""
import json, re, pathlib, sys

import printed_name
sys.path.insert(0, 'scripts')
root = pathlib.Path('crabomination_catalog/src')
fn_re = re.compile(r'^pub fn (\w+)\(\) -> CardDefinition', re.M)
name_re = re.compile(r'(?:name:\s*|[a-z_]+\(\s*)"((?:[^"\\]|\\.)*)"')
PICKED = '--picked' in sys.argv
FANOUT = 'HostileOpponent' if PICKED else 'EachOpponent'

def body_of(src, start):
    i = src.index("{", start); depth = 0
    while i < len(src):
        depth += {"{": 1, "}": -1}.get(src[i], 0)
        if depth == 0:
            return src[start:i + 1]
        i += 1
    return src[start:]

sc = json.load(open('scripts/.scryfall_cache.json'))
def oracle(e):
    faces = e.get('card_faces') or []
    return ' '.join([e.get('oracle_text') or ''] + [f.get('oracle_text') or '' for f in faces])
PAREN = re.compile(r'\([^)]*\)')
TARGET = re.compile(r'OpponentPlayer|PlayerRef::Target\(|Selector::Target\(|R::Player\b|SelectionRequirement::Player\b|TargetOpponent')
rows = []
seen = set()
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
        text = PAREN.sub('', oracle(e))
        # A prepare spell built by a shared helper (`prepare_spell: Some(fn())`)
        # is not in this body: read only the creature face (Whiplash Wordsmith).
        faces = e.get('card_faces') or []
        if faces and 'prepare_spell: Some(' in body and '::new(' not in body.split('prepare_spell')[1][:40]:
            text = PAREN.sub('', faces[0].get('oracle_text') or '')
        if 'target opponent' not in text.lower() or (not PICKED and 'each opponent' in text.lower()):
            continue
        if FANOUT in body and not TARGET.search(body):
            rows.append((nm, mm.group(1), str(p).split('sets/')[-1]))
rows.sort()
# Known and not fixed: gate on what is new. A card that leaves the list must
# leave this one too.
READ = {
    # "Any number of target players each discard" is each opponent.
    "Ral Zarek, Guest Lecturer",
}
what = "pick the most hostile opponent" if PICKED else "fan out to each opponent"
print(f"{len(rows)} cards print \"target opponent\" and {what} instead\n")
for nm, ident, f in rows:
    print(f"- {nm}  [{f}::{ident}]")
if "--gate" in sys.argv and not PICKED:
    new, stale = [nm for nm, _, _ in rows if nm not in READ], READ - {nm for nm, _, _ in rows}
    print(f"\nunread: {new}  stale READ entries: {sorted(stale)}")
    sys.exit(1 if new or stale else 0)
