#!/usr/bin/env python3
"""Cards whose oracle says "each opponent" but whose body never names one.

The method that found Esper Sentinel and Adeline, widened from the pod decks
to the whole catalog: read the printed text for a per-opponent clause, read
the factory body for a fan-out reference, and list the ones with the first
and not the second. `--gate` exits 1 on a row outside `REVIEWED` (read row by
row by the hundred-seventy-fifth: each is a dedicated per-opponent static,
value or effect, or a token whose name collides with another card's oracle).
"""
import json, re, pathlib, sys

import printed_name

root = pathlib.Path('crabomination_catalog/src')
fn_re = re.compile(r'^pub fn (\w+)\(\) -> CardDefinition', re.M)
name_re = re.compile(r'name:\s*"((?:[^"\\]|\\.)*)"')
# Every `fn` in a file, not only the card factories: a card that says "each
# opponent loses 1 life" usually says it through a local `drain()` helper, and
# reading the factory body alone calls that a gap.
any_fn_re = re.compile(r'^(?:pub )?(?:const )?fn (\w+)', re.M)

def _factory_body(src, start):
    """The factory's source, brace-matched from its opening `{`.

    ⚠ NOT "up to the next `pub fn`". A private helper between two factories is
    otherwise read as part of the preceding card, and the card *after* such a
    helper has its own body hidden behind it — `audit_enters_tapped` had a row
    hidden that way. Brace matching also drops the trailing doc comment that
    belongs to the next card, which had read as a shipped ability.
    """
    i = src.index("{", start)
    depth = 0
    while i < len(src):
        if src[i] == "{":
            depth += 1
        elif src[i] == "}":
            depth -= 1
            if depth == 0:
                return src[start : i + 1]
        i += 1
    return src[start:]

file_src = {}
bodies = {}
for p in root.rglob('*.rs'):
    s = p.read_text()
    file_src[str(p)] = s
    for mm in fn_re.finditer(s):
        pos, ident = mm.start(), mm.group(1)
        body = _factory_body(s, pos)
        m = printed_name.match(ident, body, name_re)
        if m:
            nm = m.group(1).replace('\\"', '"').replace("\\'", "'")
            bodies.setdefault(nm, (ident, str(p), body))

SHORTCUT = pathlib.Path('crabomination_base/src/effect/shortcut.rs').read_text()
sc = json.load(open('scripts/.scryfall_cache.json'))
# A clause that is per-opponent and therefore needs a fan-out.
CLAUSE = re.compile(r'each opponent|each other player|each of your opponents', re.I)
# Trigger *timing* ("at the beginning of each opponent's upkeep", "during each
# other player's untap step") is the event system's job, not a fan-out — the
# ability already fires once per such step. Only the clauses that name
# opponents as the *recipients* of an effect need one.
TIMING = re.compile(
    r"(at the beginning of|during|before|after)[^.]{0,40}each (opponent|other player)",
    re.I)
# Reminder text in parentheses is not rules text for this purpose.
PAREN = re.compile(r'\([^)]*\)')
FANOUT = re.compile(
    r'EachOpponent|ForEachOpponent|EachOtherPlayer|EachPlayerDoes|EachPlayer\b'
    r'|OpponentCount|AllOpponents|Opponents\b'
    # the lowercase `effect::shortcut` helpers that mint the same refs
    r'|each_opponent|each_other_player|all_opponents|opponents\(|opponent_count'
    r'|EachPlayerMatching|EachOther|OpponentsLoseLife|Extort|extort'
    # Verified-correct spellings found by the first sweep: a per-opponent
    # *count*, a fan-out that names everyone but one seat, the opponents-only
    # flag on a mass effect, and the multi-seat ask arms.
    r'|OpponentsWhoLostLifeThisTurn|EachPlayerExceptControllerOf|opponents_only'
    # Read and verified 2026-10-07: one target per graveyard (Geth's Summons),
    # the voters who agreed (Model of Unity), each player's spare (Fortunate
    # Few), and the one attacking player a FFA combat has (Curse of Verbosity).
    r'|ForEachPlayerTarget|OpponentsWhoVotedTheSame|EachPlayerSparesOneTheyDontControl'
    r'|PlayerIsOpponent \{ who: PlayerRef::ActivePlayer'
    r'|TemptingOffer|OpponentPlayer|OpponentsSorceryTimingOnly|PlayersMayAccept'
    r'|JoinForces|VoteTally|Monarch|Goad')
# Read, not gaps: the per-opponent reach lives inside a dedicated variant.
# Read 2026-12-22: the whole-table reach is the named effect's / static's own
# (`EachPlayerMayPutPermanentFromHand { others_only }`, `PlayerControlsMostOf`,
# `OpponentsMaxHandSizeReduced`, the YouAttack curses' one attacking player, …).
_DEDICATED = 'dedicated variant'
REVIEWED = {
    'Illuminating Detective': 'the revealed commanders are open information already; its count is over the opponents',
    'Advice from the Fae': '`PlayerControlsMostOf` is strict',
    'Aku Djinn': _DEDICATED,
    'Akuta, Born of Ash': _DEDICATED,
    'Angelic Arbiter': _DEDICATED,
    "Animus of Night's Reach": _DEDICATED,
    'Anya, Merciless Angel': _DEDICATED,
    'Astral Confrontation': _DEDICATED,
    'Benthic Anomaly': _DEDICATED,
    'Charmed Griffin': _DEDICATED,
    'Curse of Bounty': _DEDICATED,
    'Curse of Disturbance': _DEDICATED,
    'Curse of Vitality': _DEDICATED,
    'Deal Broker': _DEDICATED,
    'Death of a Thousand Stings': _DEDICATED,
    'Descendant of Kiyomaro': _DEDICATED,
    'Exile into Darkness': _DEDICATED,
    'Faerie Slumber Party': _DEDICATED,
    'Ghazbán Ogre': _DEDICATED,
    'Furious Spinesplitter': _DEDICATED,
    'Gnat Miser': _DEDICATED,
    'Gnoll War Band': _DEDICATED,
    'Greener Pastures': _DEDICATED,
    'Grudge Keeper': _DEDICATED,
    'Highcliff Felidar': _DEDICATED,
    'Hunted Wumpus': _DEDICATED,
    'I Bask in Your Silent Awe': _DEDICATED,
    'Jin-Gitaxias, Core Augur': _DEDICATED,
    'Keen-Eared Sentry': _DEDICATED,
    'Kitsune Bonesetter': _DEDICATED,
    'Locust Miser': _DEDICATED,
    'Mirri, Weatherlight Duelist': _DEDICATED,
    'O-Kagachi Made Manifest': _DEDICATED,
    'Okina Nightwatch': _DEDICATED,
    'Peer Pressure': _DEDICATED,
    "Prisoner's Dilemma": _DEDICATED,
    'Rivalry': _DEDICATED,
    'Rose, Cutthroat Raider': _DEDICATED,
    'Secretkeeper': _DEDICATED,
    'Seeker of Slaanesh': _DEDICATED,
    'Sokenzan Renegade': _DEDICATED,
    'Sudden Salvation': _DEDICATED,
    'Summon: Valefor': _DEDICATED,
    'Tempting Wurm': _DEDICATED,
    'The Fallen': _DEDICATED,
    'The Mindskinner': _DEDICATED,
    'Thoughtbound Primoc': _DEDICATED,
    'Ultimate Magic: Meteor': _DEDICATED,
    'Unstable Glyphbridge': _DEDICATED,
    'Absolute Virtue': 'StaticEffect::ControllerProtectionFromMatching { ControlledByOpponent }',
    'Alhammarret, High Arbiter': 'Effect::NameCardAmongOpponentsHands',
    'Avatar': "token-name collision (Ajani Goldmane's Avatar is not the cached 'Avatar' oracle)",
    'Damping Engine': 'StaticEffect::MostPermanentsCantPlay',
    'Grim Reminder': 'Effect::SearchRevealPunishSameNameCasters walks the opponents',
    'Itazura, Lingering Wick': 'Effect::OpponentsBidDamageForFreeCast',
    "Kaya, Spirits' Justice": 'per-controller slots 1..8 with DifferentControllerFromTargetSlot',
    'Lavinia, Azorius Renegade': 'StaticEffect::OpponentsCantCastNoncreatureAboveLandCount',
    'Malcolm, Keen-Eyed Navigator': 'a once-per-batch DealsDamageToPlayer trigger (CR 603.2c)',
    'Own the Day': 'Value::OpponentsAttackedThisTurn',
    'Sculpted Sunburst': 'Effect::ChooseCreaturesByPowerExileRest',
    'Spikeshell Harrier': "Effect::ReduceSpeedIfFastest compares every player's speed",
    'Trove of Temptation': 'StaticEffect::OpponentsMustAttackYouWithAtLeastOne',
    'Ward of Bones': 'StaticEffect::OpponentsWithMoreCantPlayThatType',
    'Wizard': "token-name collision (Kasmina's Wizard is not the cached 'Wizard' oracle)",
    "You've Been Caught Stealing": 'Value::OpponentsDealtDamageThisTurn',
}
rows = []
for nm, (ident, path, body) in bodies.items():
    e = sc.get(nm)
    if not isinstance(e, dict):
        continue
    text = PAREN.sub('', printed_name.oracle(e) or '')
    clauses = [l for l in re.split(r'[.\n]', text) if CLAUSE.search(l)]
    clauses = [c for c in clauses if not TIMING.search(c)]
    if not clauses:
        continue
    # Inline every same-file helper the body calls (one level is enough —
    # the helpers are leaves).
    # …and the `effect::shortcut` helpers, which live in another crate and are
    # where most of these clauses actually say `EachOpponent` (`drain`,
    # `etb_drain`, `dies_drain`, `magecraft`, `extort`, …).
    srcs = [file_src[path], SHORTCUT]
    reach = body
    for callee in set(re.findall(r'\b([a-z_][a-z0-9_]*)\(', body)):
        for src in srcs:
            m = re.search(r'^(?:pub )?fn ' + callee + r'\b', src, re.M)
            if m:
                nxt = re.search(r'^(?:pub )?fn ', src[m.end():], re.M)
                reach += src[m.start(): m.end() + (nxt.start() if nxt else len(src))]
    if FANOUT.search(reach):
        continue
    rows.append((nm, ident, path.split('/')[-1], clauses[0].strip()))
rows = [r for r in rows if r[0] not in REVIEWED]
rows.sort()
print(f"{len(rows)} implemented cards print a per-opponent clause with no fan-out ref in the body\n")
for nm, ident, f, clause in rows:
    print(f"- {nm}  [{f}::{ident}]")
    print(f"    {clause[:170]}")
if '--gate' in sys.argv and rows:
    sys.exit(1)
