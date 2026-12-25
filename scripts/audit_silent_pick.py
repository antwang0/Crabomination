#!/usr/bin/env python3
"""Picks the engine makes for a player without asking anybody.

`audit_unposed_choice.py` finds an arm that reads the decider and asks no person.
An arm that ranks its candidates (`max_by_key`, `sort_by_key`, …) and takes the
best reads no decider at all, so that one can't see it: Fact or Fiction split and
chose its own piles until 2026-12-22. `person_picks` and its siblings
(`game/rehearsal.rs`) are the fix — a bot keeps the ranking.

A finding: an `Effect` arm, with the helper it hands over to, that ranks and never
asks. `--gate` exits 1 on an unlisted one or a stale entry.
"""
import glob
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GAME = os.path.join(ROOT, "crabomination", "src", "game")
# The first match in a library or on a player's board is a pick too (Infernal Tutor took the top card, 2026-12-25).
FIRST = (
    r"\.(?:library|battlefield)\s*\.iter\(\)\s*(?:\.take\([^()]*(?:\([^()]*\))?[^()]*\)\s*)?"
    r"\.(?:find|position)\(\|c\|\s*(?!\{?\s*c\.id == )"
)
RANKS = re.compile(r"\b(?:max|min)_by(?:_key)?\(|\bsort(?:_unstable)?_by(?:_key)?\(|" + FIRST)
ASKS = re.compile(
    r"\bask_|decide_for|person_|poses_|pose_|choose_up_to_cards|choose_exactly_cards|suspend_signal = Some|takes_free_cast|decide_or_policy|decide_inline|name_seat|name_opponent|chosen_color_or"
    r"|choose_opponent_at_once|choose_seat|ask_entering|entering_choice|ask_controller|asks_|_asking"
    r"|choose_one_then|choose_some_then|may_pick_one|\.decide\("
)
ARM = re.compile(r"^            (?:\| )?Effect::(\w+)")
FN = re.compile(r"^(?:    )?(?:pub(?:\([a-z]+\))? )?fn (\w+)")

ORDER = "an order, not a choice"
REVIEWED = {
    "RollAndStoreDice": ORDER,
    "CounterSpell": ORDER,
    "CounterSpellExileMayPlayFree": ORDER,
    "CounterAbility": ORDER,
    "NoteSpentManaTypeOnSource": "a type of mana spent, not a choice",
    "TreasurePerPairedManaValueInHand": "a count",
    "SearchSameNameToBattlefield": "every match has the same name",
    "SearchOpponentLibraryForSameName": "every match has the same name",
    "NameCardRevealUntilThenBin": "the first one revealed",
    "RevealUntilCreatureBecomeCopy": "the first one revealed",
    "RevealUntilPutAttachedElseHand": "the first one revealed",
    "Meld": "the one pair",
    "Earthbend": "the target; its fallback is a delayed body's",
}


def functions():
    out = {}
    for path in glob.glob(GAME + "/**/*.rs", recursive=True):
        with open(path, encoding="utf-8") as f:
            lines = f.read().split("\n")
        heads = [(i, m.group(1)) for i, line in enumerate(lines) if (m := FN.match(line))]
        for (at, name), (end, _) in zip(heads, heads[1:] + [(len(lines), "")]):
            out.setdefault(name, "\n".join(lines[at:end]))
    return out


def main():
    fns = functions()
    with open(os.path.join(GAME, "effects", "mod.rs"), encoding="utf-8") as f:
        lines = f.read().split("\n")
    start = next(i for i, line in enumerate(lines) if "fn run_effect_body(" in line)
    heads = [(i, m.group(1)) for i, line in enumerate(lines) if i > start and (m := ARM.match(line))]
    rows = {}
    for (at, name), (end, _) in zip(heads, heads[1:] + [(len(lines), "")]):
        body = "\n".join(lines[at:end])
        if end - at < 14:
            # A short arm hands over to a helper: read that too.
            for call in set(re.findall(r"self\s*\.(\w+)\(", body)):
                if len(fns.get(call, "")) < 9000:
                    body += fns.get(call, "")
        if name not in rows and RANKS.search(body) and not ASKS.search(body):
            rows[name] = f"effects/mod.rs:{at + 1}"
    new = {n: w for n, w in rows.items() if n not in REVIEWED}
    stale = [n for n in REVIEWED if n not in rows]
    for name, where in new.items():
        print(f"{where}: {name}")
    for name in stale:
        print(f"STALE: {name} asks now, or is gone")
    if "--open" in sys.argv:
        for name, where in rows.items():
            print(f"{where}: {name} — {REVIEWED.get(name)}")
    print(f"{len(rows)} arms rank and ask nobody, {len(new)} unreviewed, {len(stale)} stale")
    if "--gate" in sys.argv and (new or stale):
        sys.exit(1)


if __name__ == "__main__":
    main()
