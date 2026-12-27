#!/usr/bin/env python3
"""CR 608.2c / 118.3 — "[cost]. If you do, [payoff]" whose payoff isn't gated.

Joins each definition's oracle (scripts/.scryfall_cache.json) and lists cards
whose oracle has "[sacrifice|discard|exile|return] …. If you do," and whose
definition carries no gate (no If / LastMoved / *ThisResolution / MayDo …).
`--may` lists the "you may [cost]. If you do" side instead: MayDo bodies whose
opening step `game/effects/may_cost.rs` doesn't check. Report only; read each
row against the card (most are zero-valued payoffs on a failed cost).

    python3 scripts/audit_if_you_do.py [--may] [--gate]

`--gate` (run by `audit_gates.py`): exit 1 on a row not in `READ` — every row
there was read against its card (fifty-first / fifty-second runs) and is gated
by the engine arm, a target that fizzles, or a zero-valued payoff.
"""
import json, os, re, sys

import printed_name

ROOT = os.path.join(os.path.dirname(__file__), '..')
d = json.load(open(os.path.join(ROOT, 'scripts/.scryfall_cache.json')))
fns = {}
for root, _, files in os.walk(os.path.join(ROOT, 'crabomination_catalog/src/sets')):
    for f in files:
        if f.endswith('.rs'):
            p = os.path.join(root, f)
            s = open(p).read()
            for m in re.finditer(r'\npub fn ([a-z0-9_]+)\(\) -> CardDefinition \{(.*?)\n\}', s, re.S):
                fns[m.group(1)] = (p, m.group(2))
frozen = ''.join(open(os.path.join(ROOT, 'crabomination/src', f)).read()
                 for f in ('cube.rs', 'sos_mode.rs', 'fra_mode.rs', 'draft.rs'))
may = '--may' in sys.argv
gate = '--gate' in sys.argv
# Read, gated one level down (an engine arm, an entry/additional cost, a fizzling target, X = 0).
READ = {
    "Map to Lorthos's Temple",
    'Boneyard Aberration', 'Ogre-Head Helm', 'Preponderant Pearl', 'Bloodletter',  # gated on where the source still is
    # Gated on the creature having gone back (`if_moved`).
    'Alora, Cheerful Assassin', 'Alora, Cheerful Mastermind', 'Alora, Cheerful Scout', 'Alora, Cheerful Thief',
    'Alora, Cheerful Swashbuckler',
    'Fear of Change',  # gated on another creature being there to exile
    "Flameskull",  # gated on the exile having happened (`ExiledThisResolution`)
    "Emeritus of Ideation",  # MayDo behind "eight cards in your graveyard"
    'Blue Mage\'s Cane', 'Breath of Fury', 'Feather, the Redeemed', 'Flickerform', 'Heart of Yavimaya', 'Kindle the Carnage',
    'Kjeldoran Outpost', 'Lake of the Dead', 'Lilah, Undefeated Slickshot', 'Lotus Vale', 'Nyla, Shirshu Sleuth', 'Scorched Ruins',
    'Search the City', 'Soldevi Excavations', 'Balduvian Trading Post', 'Tawnos\'s Coffin', 'Thief of Existence', 'Transmute Artifact',
    'Triumph of Saint Katherine',
    # --may: the opening step is checked in the resolver or the payoff is zero on a failed cost.
    'Aegis Sculptor', 'Aven Mimeomancer', 'Brenard, Ginger Sculptor', 'Carrion Imp', 'Council\'s Deliberation',
    'Dreamcatcher', 'Flaring Cinder', 'Fugitive of the Judoon', 'Hazoret\'s Monument', 'Herigast, Erupting Nullkite',
    'Indoctrination Attendant', 'King Macar, the Gold-Cursed', 'Kozilek\'s Return', 'Master Skald',
    'Moonstone, Harsh Mistress', 'Neera, Wild Mage', 'Raff, Weatherlight Stalwart', 'Rooting Kavu', 'Sanctuary Wall',
    'Sinister Concierge', 'Skywarp Skaab', 'Sphinx\'s Approach', 'Sphinx-Bone Wand', 'Temur Sabertooth',
    'The Day of the Doctor', 'The Master, Gallifrey\'s End', 'Trickster\'s Talisman',
}
GATE = r'Effect::If|LastMoved|if_discarded|Sacrificed|ThisResolution|Reflexive|Discarded|Moved|PayOrElse'
COVERED = r'Effect::(Discard|Sacrifice|SacrificeAndRemember|RemoveCounter|SacrificeSource|ExileFromGraveyard|ExileChosenFromHand|PutCardsFromHandOnBottom|Blight|Tap|LoseLife)\b'
rows = []
for n, c in sorted(d.items()):
    if not isinstance(c, dict):
        continue
    o = printed_name.oracle(c) or ''
    fn = re.sub(r'[^a-z0-9]+', '_', n.lower().replace("'", '').replace(',', '')).strip('_')
    if fn not in fns:
        continue
    path, body = fns[fn]
    tag = 'FROZEN ' if fn in frozen else ''
    if may:
        if not re.search(r'you may (put|return|exile|sacrifice|discard|tap|pay)[^.]*\. If you do,', o, re.I):
            continue
        for m in re.finditer(r'MayDo \{\s*description:[^\n]*\n\s*body: Box::new\(Effect::Seq\(vec!\[\s*([A-Za-z:_]+)[ {(]([^\n]*)', body):
            if re.match(COVERED, m.group(1)) or re.search(GATE, body[m.end():m.end() + 1500]):
                continue
            rows.append(f'{tag}{n} | {os.path.basename(path)} | {m.group(1)} {m.group(2)[:60]}')
    else:
        for sent in re.findall(r'(?:^|[.\n] ?)((?:[A-Z][^.\n]*?, )?(?:sacrifice|discard|exile|return)[^.\n]*\. If you do,[^.\n]*)', o, re.I):
            if re.search(r'\bmay\b|unless', sent.split('. If you do')[0], re.I) or re.search(GATE + r'|MayDo|MaySacrifice', body):
                continue
            rows.append(f'{tag}{n} | {os.path.basename(path)} | {sent[:120]}')
            break
print('\n'.join(rows))
print(f'# {len(rows)} rows')
if gate:
    new = sorted({r.split(' | ')[0].removeprefix('FROZEN ').strip('"') for r in rows} - READ)
    print(f'# gate: {len(new)} unread row(s){": " + ", ".join(new) if new else ""}')
    if not may:  # `audit_gates.py` passes only `--gate`: check the `--may` side too.
        import subprocess
        new = new or subprocess.run([sys.executable, __file__, '--may', '--gate']).returncode != 0
    sys.exit(1 if new else 0)
