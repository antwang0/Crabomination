#!/usr/bin/env python3
"""Mid-resolution choices no player is ever asked.

CR 608.2d — a choice an effect calls for is the named player's. An arm that
reads `self.decider` directly gets the engine's default for every seat of a live
game: a person at a UI, and a pod's bot, never see the question (the 2026-12-22
census found some 60 such arms, manifest dread and Mother of Runes among them). `game/effects/choices.rs` (`poses_choices`) and the `ask_seat_*` family
are the fix.

A finding: an arm or fn under `game/effects/` with a `.decide(` and no asking
call in it. `--gate` exits 1 on an unlisted one or a stale entry.
"""
import glob
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EFFECTS = os.path.join(ROOT, "crabomination", "src", "game", "effects")
HEAD = re.compile(r"^(?: {12}(?:\| )?Effect::(\w+)|    (?:pub(?:\([a-z]+\))? )?fn (\w+))")
# The colour pickers read the decider for their callers.
DECIDE = re.compile(r"\bdecide\(|\bchosen_(?:mana_color|color_or|color_aimed|color_for_source|color_set)\(")
ASKS = re.compile(
    r"seat_prompts|seat_suspends|poses_|asks_immediate|suspend_signal = Some|ask_seat|ask_entering|as_enters_answer|pose_color|entering_choice|entry_answer"
    r"|each_opponent_picks_one|choose_up_to_cards"
)

RANDOM = "not a choice: a die or coin the decider scripts for tests"
OFF_STACK = "OPEN: as a permanent enters, or off the stack; nowhere to park — `ask_entering` would let a policy answer"
OPEN_ASK = "OPEN: asked after the arm has already changed something, so it needs a continuation"
RETARGET = "OPEN: new targets for a copy or a moved spell, asked mid-loop with the stack item in hand"
TWO_COLORS = "OPEN: two colour picks in one arm; `pose_color` is an arm's only ask"
MANA = "a person's colours come through `add_mana_asking`, which runs this"
REVIEWED = {
    "roll_one_die": RANDOM,
    "paid_die_reroll": RANDOM,
    "choose_seat_at_once": OFF_STACK,
    "add_mana_kept_this_turn_any_one_color": MANA,
    "add_mana_kept_this_turn_any_colors": MANA,
    "add_mana_kept_this_turn_of_colors": MANA,
    "AddManaAmongColorsOf": MANA,
    "place_card_in_dest": "`Effect::Move` asks a prompting owner before the move",
    "repoint_copy_slot": RETARGET,
    "retarget_slot_matching": RETARGET,
    "choose_commander_in_command_zone": "OPEN: which of two partners a cast or fetch takes; its callers would each have to park",
    "ReplaceColorWord": TWO_COLORS,
    "ReplaceBasicLandType": TWO_COLORS,
    "ChooseTwoColorsForSource": TWO_COLORS,
    "LandsBecomeChosenBasicType": TWO_COLORS,
    "resolve_exile_top_mint_per_chosen_color": "OPEN: a colour pick, not yet through `pose_color`",
    "cast_exiled_free": OPEN_ASK,
    "exile_until_cast_one_take_one": OPEN_ASK,
    "each_other_player_may_copy": OPEN_ASK,
    "resolve_exchange_control_choosing": OPEN_ASK,
    "guess_mana_value_then_cast": OPEN_ASK,
    "offer_die_shift": OPEN_ASK,
    "FlipCoinsUntilLoseOrStop": OPEN_ASK,
    "ExileUntilNonlandMayPayEnergyToCast": OPEN_ASK,
    "ThievesAuction": OPEN_ASK,
    "AlternatingExileFromHand": OPEN_ASK,
    "KnowledgePool": OPEN_ASK,
    "ReturnSelfDeployBlocker": OPEN_ASK,
    "GuessTopCardKind": "OPEN: the kind is drawn at random first; a re-run would draw again",
    "EachPlayerChoosesCreatureTypeThen": "OPEN: there is no logged creature-type ask",
    "RevealLibraryNamedCountPunish": "OPEN: a number pick over a hidden library (Mindblaze)",
    "WishToLibrary": "OPEN: a sideboard pick",
    "ChooseSector": "no Commander card (Space Beleren)",
}


def main():
    rows = {}
    for path in sorted(glob.glob(EFFECTS + "/**/*.rs", recursive=True)):
        with open(path, encoding="utf-8") as f:
            lines = f.read().split("\n")
        heads = [(i, m.group(1) or m.group(2)) for i, line in enumerate(lines) if (m := HEAD.match(line))]
        for (at, name), (end, _) in zip(heads, heads[1:] + [(len(lines), "")]):
            body = [line for line in lines[at:end] if not line.lstrip().startswith("//")]
            hits = [line for line in body if DECIDE.search(line)]
            if hits and not ASKS.search("\n".join(body)):
                rows[name] = f"{os.path.relpath(path, ROOT)}:{at + 1}"
    new = {n: w for n, w in rows.items() if n not in REVIEWED}
    stale = [n for n in REVIEWED if n not in rows]
    for name, where in sorted(new.items(), key=lambda r: r[1]):
        print(f"{where}: {name}")
    for name in stale:
        print(f"STALE: {name} asks now, or is gone")
    if "--open" in sys.argv:
        for name, where in rows.items():
            print(f"{where}: {name} — {REVIEWED.get(name)}")
    print(f"{len(rows)} arms read the decider and ask nobody, {len(new)} unreviewed, {len(stale)} stale")
    if "--gate" in sys.argv and (new or stale):
        sys.exit(1)


if __name__ == "__main__":
    main()
