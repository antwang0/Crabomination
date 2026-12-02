#!/usr/bin/env python3
"""Printed "target" in an instant / sorcery or an activated / triggered /
loyalty ability vs the encoded effect's target selectors (CR 115.1a-d: they
target only when their text says "target"; `audit_target_counts.py` skips a
spell with no slot at all).

An ability printed with "target" but encoded untargeted ignores hexproof,
shroud, protection and ward and never fizzles (CR 608.2b); one encoded with a
slot but printed "each" / "choose" wrongly does. Per card, the printed lines
are classed (trigger: "When/Whenever/At"; activated: "<cost>: <effect>";
loyalty: "+N: / −N:") and counted by whether they say "target"; a row is a
class whose printed count differs from the encoded abilities with a slot.

    cargo build -p crabomination --bin dump_cards
    target/debug/dump_cards --ability-targets > /tmp/at.tsv
    python3 scripts/audit_ability_targets.py /tmp/at.tsv [--pod] [--gate]
"""

import json
import os
import re
import sys
from collections import defaultdict

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from audit_counter_kinds import CACHE, oracle_of, pod_idents, snake  # noqa: E402

# Reviewed rows: (name, kind) -> why an untargeted encoding stands. Graveyard
# picks ("G") lose only the CR 608.2b fizzle; "C" rows are another player's
# choice the engine makes as a resolution pick.
G = "graveyard target modelled as a resolution pick"
REVIEWED = {
    ("Arashin Sunshield", "triggered"): G,
    ("Digsite Conservator", "activated"): G,
    ("Rooftop Percher", "triggered"): G,
    ("Unlicensed Hearse", "activated"): G,
    ("Tymaret, Chosen from Death", "activated"): G,
    ("Kaya, Orzhov Usurper", "loyalty"): G + " (+1)",
    ("Sorin, Vengeful Bloodlord", "loyalty"): G + " (-X)",
    ("Ral Zarek, Guest Lecturer", "loyalty"): G + " (-2); -1 any-number discard is EachPlayer-shaped",
    ("Territorial Kavu", "triggered"): G,
    ("The Unspeakable", "triggered"): G,
    ("Dawn of the Dead", "triggered"): G,
    ("Iname, Life Aspect", "triggered"): G + " (any number: all)",
    ("Nethroi, Apex of Death", "triggered"): G + " (total power 10)",
    ("Uldaros Theorix", "triggered"): G + " (one per card type)",
    ("Power Pack", "triggered"): G + " (chosen at random)",
    ("Mimeoplasm, Revered One", "activated"): "target in exile among the cards it exiled: a linked pick",
    ("Atris, Oracle of Half-Truths", "triggered"): "C: the pile-splitting opponent",
    ("Magus of the Abyss", "triggered"): "C: 'of their choice' destroy",
    ("Necrotic Plague", "triggered"): "C: the dying creature's controller picks the host",
    ("Confusion in the Ranks", "triggered"): "C: the entering permanent's controller picks the swap",
    ("Oath of Druids", "triggered"): "C: OathCatchUp checks 'an opponent with more' (CR 115 player choice)",
    ("Oath of Lieges", "triggered"): "C: OathCatchUp checks 'an opponent with more'",
    ("Witch Hunt", "triggered"): "target opponent chosen at random: RandomOpponent",
    ("Curse of Surveillance", "triggered"): "INCOMPLETE_CARDS: 'any number of target players' collapsed",
    ("Quicksmith Rebel", "triggered"): "'target artifact you control': ChoosePermanentForSource (your own)",
    ("Quicksmith Spy", "triggered"): "'target artifact you control': ChoosePermanentForSource (your own)",
    ("Chorale of the Void", "triggered"): "the attack trigger rides the Aura's equipped_bonus (targets there)",
    ("Psychic Battle", "triggered"): "'the target or targets remain unchanged' is about other spells",
    ("Portal Manipulator", "triggered"): "ENGINE_BACKLOG: trigger-time redirect (Commander NEXT rules leads)",
    ("Weaver of Lies", "triggered"): "'any number of target' morphs: all of them (approximation)",
    ("Chong and Lily, Nomads", "triggered"): "'any number of target Sagas you control': all of yours",
    ("Candelabra of Tawnos", "activated"): "'X target lands': X of your lands (approximation)",
    ("Krosan Restorer", "activated"): "threshold 'up to three target lands': doc-commented auto-pick",
    ("Fell Stinger", "triggered"): "'target player' bound to you inside exploit (doc comment)",
    # Spells (instants / sorceries; `dump_cards --ability-targets` "spell0").
    **{(n, "spell"): G for n in (
        "Afterlife from the Loam", "Aphetto Dredging", "Back for Seconds", "Command the Dreadhorde",
        "Divergent Equation", "Fight On!", "Footbottom Feast", "Frantic Salvage", "Hazel's Nocturne",
        "Nostalgic Dreams", "Return to the Ranks", "Reunion of the House", "Shred Memory", "Dead Revels",
        "Macabre Waltz", "Piper's Melody", "Proclamation of Rebirth", "Restless Dreams", "Rydia's Return",
        "Sanguine Indulgence")},
    ("Valley Rally", "spell"): "the target rides the gift half (`gift.gifted_effect`)",
    ("Wildfire Howl", "spell"): "the target rides the gift half (`gift.gifted_effect`)",
    ("Cultural Exchange", "spell"): "two-player exchange approximation (ExchangeControlChoosing)",
    ("Explosion of Riches", "spell"): "'target opponent chosen at random': RandomOpponent",
    ("Fortune's Favor", "spell"): "C: the pile-splitting opponent",
    ("Reversal of Fortune", "spell"): "C: target opponent reveals (custom effect)",
    ("Paradoxical Outcome", "spell"): "'any number of target … you control': all of yours (approximation)",
    ("Peek", "spell"): "'look at target player's hand' — the look is informational only",
    ("Settle the Wreckage", "spell"): "the attackers are all one player's (CR 506.2); the player isn't targeted",
    ("Turtle Tracks", "spell"): "'any number of target players may each search': you only (approximation)",
    ("Darkpact", "spell"): "ante",
    # Unseated (whole-catalog run).
    ("Rag Dealer", "activated"): G,
    ("Griffnaut Tracker", "triggered"): G,
    ("Soul-Shackled Zombie", "triggered"): G,
    ("Faerie Macabre", "activated"): G,
    ("Knight of Dusk", "activated"): "'target creature blocking this': a blocker pick (no hexproof check)",
    ("Flowstone Salamander", "activated"): "'target creature blocking it': a blocker pick",
    ("Godo's Irregulars", "activated"): "'target creature blocking it': a blocker pick",
    ("Goblin Test Pilot", "activated"): "'any target chosen at random': RandomAmong",
    ("Echo Chamber", "activated"): "C: 'an opponent chooses target creature they control'",
    ("Thran Tome", "activated"): "C: the opponent's pick of the revealed card",
    ("The Abyss", "triggered"): "C: 'of their choice' destroy",
    ("Oath of Ghouls", "triggered"): "C: OathCatchUp",
    ("Oath of Scholars", "triggered"): "C: OathCatchUp",
    ("Wave Elemental", "activated"): "'up to three target creatures': resolution pick (an activated fan-out needs the bot's additional_targets)",
    ("Mishra's Helix", "activated"): "'X target lands': resolution pick",
}

TARGET = re.compile(r"\btargets?\b(?! you\b)", re.I)
NOT_OWN = re.compile(r"becomes? the targets? of|\bthat targets?\b|\bnew targets?\b|change the targets?|"
                     r"\btargets (?:only|a|an|one|two|it|this|that|you|another|each|exactly)\b|"
                     r"\bwith a single target\b|copy (?:it|that spell)|could target|copy targets|be the targets? of|"
                     r"(?:with|chooses?|selects?) (?:one or more|any number of) targets|deal damage to any target this", re.I)
KEYWORD_LINE = re.compile(
    r"^(?:Equip|Reconfigure|Fortify|Ninjutsu|Commander ninjutsu|Cycling|\w+cycling|Flashback|Unearth|Embalm|Eternalize|"
    r"Scavenge|Outlast|Crew|Station|Saddle|Boast|Level up|Craft|Transmute|Forecast|Bloodrush|Channel|Encore|"
    r"Adapt|Monstrosity|Exhaust|Megamorph|Morph|Disguise|Kicker|Bestow|Dash|Blitz|Evoke|Escape|Suspend|Prototype|"
    r"Mutate|Reinforce|Aura swap|Auto|Spectacle|Surge|Madness|Overload|Plot|Foretell|Disturb|Specialize|Squad|"
    r"Backup|Offspring|Ward|Enlist|Partner|Afterlife|Fabricate|Afflict|Annihilator|Cumulative upkeep|Echo|Buyback|"
    r"Entwine|Retrace|Jump-start|Aftermath|Rebound|Mobilize|Gift|Impending|Sneak|Firebending|Web-slinging|Harmonize|"
    r"Max speed|Start your engines|Freerunning|Emerge|Casualty|Bargain|Training|Myriad|Melee|Exploit|Ravenous|"
    r"Living weapon|For Mirrodin|Toxic|Job select|Tiered|Warp|Mayhem|Void)\b", re.I)


def classify(line):
    if re.match(r"^(?:When|Whenever|At )", line):
        return "triggered"
    if re.match(r"^[+−\-]?(?:\d+|X):", line):
        return "loyalty"
    head, sep, _ = line.partition(":")
    if sep and ("{" in head or re.search(r"\b(?:Sacrifice|Discard|Exile|Pay|Tap|Remove|Return|Collect)\b", head)) \
            and not re.search(r"\b(?:When|Whenever|choose)\b", head):
        return "activated"
    return None


def printed(oracle, spell=False):
    """kind -> [has_target per printed line]; an instant / sorcery's
    unclassified lines are its one "spell" entry."""
    out = defaultdict(list)
    spell_body = []
    # Granted / token abilities in quotes belong to another object.
    oracle = re.sub(r"“[^”]*”|\"[^\"]*\"", "", oracle)
    # Modal bullets belong to the ability line above them.
    oracle = re.sub(r"\n\u2022", " \u2022", oracle)
    for line in oracle.split("\n"):
        line = line.strip()
        if not line or KEYWORD_LINE.match(line):
            continue
        # Chapter / modal-bullet lines aren't abilities here; a station tier
        # or level band owns every line after it (`station` / `level_bands`).
        if re.match(r"^(?:\d+\+ \||Level \d|LEVEL \d)", line):
            break
        if re.match(r"^(?:[IVX]+(?:, [IVX]+)*\s*—|•)", line):
            continue
        kind = classify(line)
        if not kind:
            spell_body.append(line)
            continue
        body = line.split(":", 1)[1] if kind != "triggered" else line
        # A reflexive "When you do" / delayed trigger's target is the
        # nested effect's; the encoding may count it either way.
        reflexive = bool(re.search(r"\bwhen you do\b|\bwhen (?:that|it) (?:dies|enters|leaves)", body, re.I))
        has = bool(TARGET.search(re.sub(NOT_OWN, "", body)))
        out[kind].append((has, reflexive))
    if spell:
        # A spell's own "target" — not a delayed / reflexive trigger's.
        body = re.sub(r"\. When (?:you do|that|this|it)\b[^.]*", "", " ".join(spell_body))
        body = re.sub(r"(?:Gift|Spree|Delve|Convoke|Suspend|Affinity)\b[^\n]*?(?=[A-Z])", "", body)
        out["spell"].append((bool(TARGET.search(re.sub(NOT_OWN, "", body))), False))
    return out


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    if not args:
        sys.exit(__doc__)
    pod = pod_idents() if "--pod" in sys.argv else None
    cache = {k: v for k, v in json.load(open(CACHE, encoding="utf-8")).items() if isinstance(v, dict)}
    lower = {k.lower(): v for k, v in cache.items()}
    enc = defaultdict(lambda: defaultdict(list))
    for line in open(args[0], encoding="utf-8"):
        name, where, slots, req, nested = line.rstrip("\n").split("\t")
        kind = re.sub(r"\d+$", "", where)
        enc[name][kind].append((int(slots) > 0 or req == "1", nested == "1"))
    rows = []
    flagged = set()
    for name, kinds in sorted(enc.items()):
        if pod is not None and snake(name) not in pod:
            continue
        card = cache.get(name) or lower.get(name.lower())
        if not card or card.get("card_faces"):
            continue
        tl = card.get("type_line") or ""
        pr = printed(oracle_of(card), spell="Instant" in tl or "Sorcery" in tl)
        for kind in ("spell", "triggered", "activated", "loyalty"):
            p = pr.get(kind, [])
            e = kinds.get(kind, [])
            # Only compare classes whose ability counts agree: a mismatch in
            # count is a different scan's (missing / synthesized abilities).
            if len(p) != len(e) or not p:
                continue
            pt = sum(h for h, _ in p)
            # Printed "target" with no target selector anywhere in the
            # encoding: an untargeted stand-in (CR 115.1b-d). The reverse
            # direction is mostly "that player" bound to slot 0 by the event
            # (`audit_that_player.py`), so it is reported only on `--both`.
            nested = sum(s or n for s, n in e)
            if pt > nested:
                flagged.add((name, kind))
            if pt > nested and (name, kind) not in REVIEWED:
                rows.append(f"{name:42} {kind:10} printed-target {pt} encoded-any {nested} (of {len(p)})")
            elif "--both" in sys.argv and pt < sum(s for s, _ in e) and not any(r for _, r in p):
                rows.append(f"{name:42} {kind:10} printed-target {pt} encoded-slot {sum(s for s, _ in e)} (of {len(p)})")
    if pod is None:
        rows += [f"stale REVIEWED entry: {k}" for k in sorted(set(REVIEWED) - flagged)]
    for r in rows:
        print(r)
    print(f"{len(rows)} rows", file=sys.stderr)
    if "--gate" in sys.argv and rows:
        sys.exit(1)


if __name__ == "__main__":
    main()
