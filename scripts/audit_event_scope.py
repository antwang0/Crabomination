#!/usr/bin/env python3
"""Printed trigger subjects vs the definition's `EventScope` (exploratory).

`audit_step_scope.py` reads "whose step"; this reads "whose object / whose
act" on event triggers: "whenever you cast" / "an opponent casts" / "a player
casts", "a creature you control dies" / "an opponent controls" / "a creature
dies", and the same for draws, life gain, discards, sacrifices and lands. At
N > 2 a `YourControl` trigger printed "a player" misses most of the table,
and an `AnyPlayer` trigger printed "an opponent" fires on its controller's
own acts. A row whose trigger carries a filter is reported apart (the filter
may decide the side). `--other` reads the self half instead: "whenever
another creature … dies / enters / attacks" with no self-exclusion, and
"whenever a creature you control …" whose every trigger excludes the source
(a token copy of Securitron Squadron sees its own entry). `--types` reads the
subject's type ("whenever an artifact / a land / an Elf … enters", "you cast
a noncreature spell", "a Zombie you control dies / attacks"): a filter that
never names it fires on every permanent (Daxos gained life off land drops).
Read clean: Riku (modal = modes chosen), Vanquisher's Banner (chosen type).

    target/release-fast/dump_cards --grep "" > /tmp/all.tsv
    target/release-fast/dump_cards --pod > /tmp/pod.txt
    python3 scripts/audit_event_scope.py /tmp/all.tsv [--pod /tmp/pod.txt] [--gate]
"""

import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CACHE = os.path.join(ROOT, "scripts", ".scryfall_cache.json")

ANY_ADJ = r"(?:(?:another|a|an|one or more(?: other)?|each(?: other)?) )(?:non-?token |nontoken |token |legendary |other |nonland |noncreature |artifact |enchantment |land |creature |planeswalker |permanent |[a-z]+ ){0,3}"
OPP = r"(?:an opponent controls|your opponents control|you don't control|under an opponent's control|an opponent owns)"
MINE = r"(?:you control|you own|under your control)"
# (EventKind regex, printed phrase -> side). Phrases are matched after the
# card's name is replaced by "~", lowercased, reminder text dropped.
CLASSES = [
    ("SpellCast", [
        (r"whenever you cast", "mine"),
        (r"whenever (?:an opponent|another player|each opponent) casts", "opp"),
        (r"whenever a player casts", "any"),
    ]),
    ("CardDrawn|FirstCardDrawnThisTurn|NthCardDrawnThisTurn", [
        (r"whenever you draw", "mine"),
        (r"whenever an opponent draws", "opp"),
        (r"whenever a player draws", "any"),
    ]),
    ("LifeGained", [
        (r"whenever you gain life", "mine"),
        (r"whenever an opponent gains life", "opp"),
        (r"whenever a player gains life", "any"),
    ]),
    ("CardDiscarded|DiscardedOneOrMore", [
        (r"whenever you discard", "mine"),
        (r"whenever an opponent discards", "opp"),
        (r"whenever a player discards", "any"),
    ]),
    ("LandPlayed", [
        (r"whenever you play a land", "mine"),
        (r"whenever an opponent plays a land", "opp"),
        (r"whenever a player plays a land", "any"),
    ]),
    ("CreatureDied|CreatureOrArtifactDied|PermanentDied", [
        (r"whenever " + ANY_ADJ + MINE + r" dies", "mine"),
        (r"whenever " + ANY_ADJ + OPP + r" dies", "opp"),
        (r"whenever " + ANY_ADJ + r"dies", "any"),
    ]),
    ("EntersBattlefield", [
        (r"whenever " + ANY_ADJ + MINE + r" enters", "mine"),
        (r"whenever " + ANY_ADJ + OPP + r" enters", "opp"),
        (r"whenever " + ANY_ADJ + r"enters(?: the battlefield)? under an opponent's control", "opp"),
        (r"whenever " + ANY_ADJ + r"enters(?! the battlefield under your)", "any"),
    ]),
    ("Attacks", [
        (r"whenever " + ANY_ADJ + MINE + r" attacks", "mine"),
        (r"whenever " + ANY_ADJ + OPP + r" attacks", "opp"),
        (r"whenever " + ANY_ADJ + r"attacks(?! you| a player| one of| an opponent| your| each| and isn't)", "any"),
    ]),
    ("LifeLost", [
        (r"whenever you lose life", "mine"),
        (r"whenever an opponent loses life", "opp"),
        (r"whenever a player loses life", "any"),
    ]),
    ("CardCycled", [
        (r"whenever you cycle", "mine"),
        (r"whenever an opponent cycles", "opp"),
        (r"whenever a player cycles", "any"),
    ]),
    ("AbilityActivated|AbilityActivatedWith", [
        (r"whenever you activate", "mine"),
        (r"whenever an opponent activates", "opp"),
        (r"whenever a player activates", "any"),
    ]),
    ("Tapped|BecomesUntapped", [
        (r"whenever " + ANY_ADJ + MINE + r" becomes (?:un)?tapped", "mine"),
        (r"whenever " + ANY_ADJ + OPP + r" becomes (?:un)?tapped", "opp"),
        (r"whenever " + ANY_ADJ + r"becomes (?:un)?tapped", "any"),
    ]),
    ("Blocks", [
        (r"whenever " + ANY_ADJ + MINE + r" blocks", "mine"),
        (r"whenever " + ANY_ADJ + OPP + r" blocks", "opp"),
        (r"whenever " + ANY_ADJ + r"blocks", "any"),
    ]),
    ("TokenCreated", [
        (r"whenever you create", "mine"),
        (r"whenever an opponent creates", "opp"),
        (r"whenever a player creates", "any"),
    ]),
    ("CreatureSacrificed|PermanentSacrificed", [
        (r"whenever you sacrifice", "mine"),
        (r"whenever an opponent sacrifices", "opp"),
        (r"whenever a player sacrifices", "any"),
    ]),
]
SIDE = {
    "YourControl": "mine", "AnotherOfYours": "mine", "ActivePlayer": "mine",
    "OpponentControl": "opp", "AnyPlayer": "any",
}
# Read and accepted: Elspeth's Talent's `EnchantedBySource` also fires when an
# opponent's enchanted planeswalker activates (exposure only: the bot enchants
# its own). Imprison prints "whenever a player activates an ability of enchanted
# creature", and `EnchantedBySource` hears every activator.
ALLOWLIST = {"Elspeth's Talent", "Imprison"}


def printed_sides(oracle, phrases):
    # Phrases are listed narrow-first; a bare subject ("a creature dies")
    # counts only where no narrower phrase matched at the same position.
    by_pos = {}
    for pat, side in phrases:
        for m in re.finditer(pat, oracle):
            by_pos.setdefault(m.start(), side)
    return set(by_pos.values())


EXCL = r"AnotherOfYours|OtherThanSource|TriggerSourceIsSelf|IsSource"
# Read: the source can't be the printed subject (a land, an enchantment, a
# non-Knight Wall …), its death ends the payoff, or the self-entry is handled
# in another trigger (Denry Klin's ETB copies onto itself).
OTHER_REVIEWED = {
    "Brimstone Trebuchet", "Cathars' Crusade", "Cauldron of Essence", "Dark Prophecy",
    "Denry Klin, Editor in Chief", "Gossip's Talent", "Impact Tremors", "Indebted Samurai",
    "Kellan Joins Up", "Mm'menon, Uthros Exile", "Proper Burial", "Puresteel Paladin",
    "Rakdos Joins Up", "Sarkhan, Dragon Ascendant", "Seraph Sanctuary", "Tinybones Joins Up",
    # Open (not seated): a token copy of it would see its own entry.
    "Wildwood Mentor",
}


def other_rows(name, oracle, dbg):
    out = []
    for kind, verb in [("CreatureDied|CreatureOrArtifactDied|PermanentDied", "dies"),
                       ("EntersBattlefield", "enters"), ("Attacks", "attacks")]:
        specs = [m.group(0) for m in re.finditer(
            r"EventSpec \{ kind: (?:" + kind + r")\b[^,]*, scope: (\w+), filter: (None|Some\(.{0,300})", dbg)]
        specs = [x for x in specs if "scope: SelfSource" not in x and "FromYourGraveyard" not in x]
        if not specs:
            continue
        another = re.search(r"whenever another [a-z ]{0,40}?" + verb, oracle)
        plain = re.search(r"whenever (?:a|an) (?!opponent)[a-z ]{0,40}?you control " + verb, oracle) \
            and not re.search(r"whenever ~ or another", oracle)
        excl = [bool(re.search(EXCL, x)) for x in specs]
        if another and not plain and not any(excl):
            out.append(f"{name:45} {kind.split('|')[0]:12} printed another, every trigger includes the source")
        if plain and not another and all(excl):
            out.append(f"{name:45} {kind.split('|')[0]:12} printed you control, every trigger excludes the source")
    return out


TYPE_WORDS = {"creature": "Creature", "artifact": "Artifact", "land": "Land", "enchantment": "Enchantment",
              "planeswalker": "Planeswalker", "token": "Token", "equipment": "Equipment", "aura": "Aura",
              "vehicle": "Vehicle", "instant": "Instant", "sorcery": "Sorcery", "noncreature": "Creature",
              "nontoken": "Token", "multicolored": "Multicolor", "colorless": "Colorless", "legendary": "Legendary",
              "historic": "Legendary", "white": "White", "blue": "Blue", "black": "Black", "red": "Red",
              "green": "Green", "nonland": "Land", "nonartifact": "Artifact", "battle": "Battle",
              "modified": "Modified|Counter|Equipped|Enchanted"}
TYPE_SKIP = {"another", "other", "your", "first", "nonlegendary", "basic", "nonbasic", "snow", "permanent",
             "modal", "nonred", "chosen"}
TYPE_KINDS = [
    ("EntersBattlefield", r"whenever (?:a|an|another|one or more(?: other)?) ((?:[a-z]+ ){1,3}?)"
                          r"(?:you control |an opponent controls |)enters"),
    ("SpellCast", r"whenever you cast (?:a|an|your first|another) ((?:[a-z]+ ){0,3}?)spell"),
    ("CreatureDied|PermanentDied|CreatureOrArtifactDied",
     r"whenever (?:a|an|another|one or more(?: other)?) ((?:[a-z]+ ){1,3}?)you control dies"),
    ("Attacks", r"whenever (?:a|an|another|one or more(?: other)?) ((?:[a-z]+ ){1,3}?)you control attacks"),
]


def type_rows(name, oracle, dbg):
    out = []
    for kind, pat in TYPE_KINDS:
        specs = " ".join(m.group(0) for m in re.finditer(
            r"EventSpec \{ kind: (?:" + kind + r")\b[^,]*, scope: (\w+), filter: (?:None|Some\(.{0,900}?or_battle)", dbg)
            if "scope: SelfSource" not in m.group(0))
        if not specs:
            continue
        for m in re.finditer(pat, oracle):
            words = m.group(1).split()
            if "or" in words or "and" in words:
                continue
            for w in (x if x.endswith("ss") or x == "plains" else x.rstrip("s") for x in words):
                if w in TYPE_SKIP or (kind == "Attacks" and w == "creature"):
                    continue
                if not re.search(TYPE_WORDS.get(w, w.capitalize()), specs, re.I):
                    out.append(f"{name:45} {kind.split('|')[0]:17} {w:12} {m.group(0)}")
    return out


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    if not args:
        sys.exit(__doc__)
    pod = None
    if "--pod" in sys.argv:
        pod = {ln.strip() for ln in open(sys.argv[sys.argv.index("--pod") + 1], encoding="utf-8")}
        args = [a for a in args if a != sys.argv[sys.argv.index("--pod") + 1]]
    cache = {k: v for k, v in json.load(open(CACHE, encoding="utf-8")).items() if isinstance(v, dict)}
    by_name = {}
    for k, v in cache.items():
        by_name.setdefault(k.lower(), v)
        by_name.setdefault(k.split(" // ")[0].lower(), v)
    rows, filtered = [], []
    for line in open(args[0], encoding="utf-8"):
        name, dbg = line.rstrip("\n").split("\t", 1)
        card = by_name.get(name.lower())
        if not card or name in ALLOWLIST or (pod is not None and name not in pod):
            continue
        if card.get("card_faces"):
            continue  # a face's trigger can't be told from the other's
        oracle = re.sub(r"\([^)]*\)", "", card.get("oracle_text") or "")
        oracle = oracle.replace(name, "~").lower()
        # Token / emblem / granted triggers quote their own text: drop quotes.
        oracle = re.sub(r"\"[^\"]*\"", "", oracle)
        if "--types" in sys.argv:
            # Vanquisher's Banner: `TriggerObjectIsChosenType` alone would also
            # take a Kindred noncreature spell (none seated).
            if name != "Vanquisher's Banner":
                rows.extend(type_rows(name, oracle, dbg))
            continue
        if "--other" in sys.argv:
            if name not in OTHER_REVIEWED:
                rows.extend(other_rows(name, oracle, dbg))
            continue
        for kinds, phrases in CLASSES:
            printed = printed_sides(oracle, phrases)
            if not printed:
                continue
            have = set()
            filt = False
            for m in re.finditer(
                r"EventSpec \{ kind: (?:" + kinds + r")\b[^,]*, scope: (\w+), filter: (None|Some).*?actor_is_opponent: (\w+)",
                dbg,
            ):
                s = "OpponentControl" if m.group(3) == "true" else m.group(1)
                if s.startswith("FromYourGraveyard") or s == "SelfSource" or "Attack" in s:
                    continue
                have.add(SIDE.get(s, s))
                filt |= m.group(2) == "Some"
            if not have or printed <= have:
                continue
            row = f"{name:45} {kinds.split('|')[0]:12} def={sorted(have)} printed={sorted(printed)}"
            (filtered if filt else rows).append(row)
    for r in sorted(rows):
        print(r)
    if filtered:
        print(f"-- {len(filtered)} filtered (not gated):")
        for r in sorted(filtered):
            print("   " + r)
    print(f"{len(rows)} rows", file=sys.stderr)
    if "--gate" in sys.argv and rows:
        sys.exit(1)


main()
