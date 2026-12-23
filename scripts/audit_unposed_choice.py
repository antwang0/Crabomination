#!/usr/bin/env python3
"""Mid-resolution choices no player is ever asked.

CR 608.2d — a choice an effect calls for is the named player's. An arm that
reads `self.decider` directly gets the engine's default for every seat of a live
game: a person at a UI, and a pod's bot, never see the question (the 2026-12-22
census found some 60 such arms, manifest dread and Mother of Runes among them). `game/effects/choices.rs` (`poses_choices`) and the `ask_seat_*` family
are the fix.

The other half is `game/rehearsal.rs`, for a question that comes up after an arm
has changed something. ⚠ It must not come before a logged ask in the same arm:
the parked arm re-runs from its top and the person is asked twice.

A finding: an arm or fn under `game/` with a `.decide(` and no asking
call in it. `--gate` exits 1 on an unlisted one or a stale entry.
"""
import glob
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GAME = os.path.join(ROOT, "crabomination", "src", "game")
HEAD = re.compile(r"^(?: {12}(?:\| )?Effect::(\w+)|(?:    )?(?:pub(?:\([a-z]+\))? )?fn (\w+))")
DECIDE = re.compile(r"\bdecide\(")
ASKS = re.compile(
    r"seat_prompts|seat_suspends|poses_|asks_immediate|suspend_signal = Some|ask_seat|ask_entering|as_enters_answer|pose_color|decide_for|decide_inline|decide_or_policy|takes_free_cast|name_seat|name_opponent|chosen_color_or|rehearsed_answer|person_"
    r"|each_opponent_picks_one|choose_up_to_cards|choose_exactly_cards|wants_ui|manual_mana|pending_decision = Some"
)
REHEARSED = re.compile(
    r"\b(?:rehearsed_answer|decide_for|decide_or_policy|takes_free_cast|aim_free_cast|name_seat|name_opponent|chosen_color_or|person_\w+"
    r"|repoint_copy_\w+|retarget_\w+|choose_commander_in_command_zone)\("
)
LOGGED = re.compile(r"\b(?:ask_seat_\w+|pose_bool|pose_color|pick_to_hand|ask_opponent|ask_cast_aim)\(")

RANDOM = "not a choice: a die or coin the decider scripts for tests"
OFF_STACK = "OPEN: an opponent named for a cost or a state-based action, or before an unlogged ask; `name_seat` is the asking form"
REVIEWED = {
    "roll_one_die": RANDOM,
    "paid_die_reroll": RANDOM,
    "choose_seat_at_once": OFF_STACK,
    "ChooseUnchosenMode": "`unchosen_trigger_ask` parks a prompting seat's before this runs",
    "ChooseSector": "no Commander card (Space Beleren)",
}


def main():
    rows, twice = {}, []
    for path in sorted(glob.glob(GAME + "/**/*.rs", recursive=True)):
        with open(path, encoding="utf-8") as f:
            lines = f.read().split("\n")
        # The file's unit tests script their deciders.
        end_of_code = next((i for i, line in enumerate(lines) if line.startswith("#[cfg(test)]") and i + 1 < len(lines) and lines[i + 1].startswith("mod ")), len(lines))
        lines = lines[:end_of_code]
        heads = [(i, m.group(1) or m.group(2)) for i, line in enumerate(lines) if (m := HEAD.match(line))]
        for (at, name), (end, _) in zip(heads, heads[1:] + [(len(lines), "")]):
            body = [line for line in lines[at:end] if not line.lstrip().startswith("//")]
            hits = [line for line in body if DECIDE.search(line)]
            if hits and not ASKS.search("\n".join(body)):
                rows[name] = f"{os.path.relpath(path, ROOT)}:{at + 1}"
            rehearsed = [i for i, line in enumerate(body) if REHEARSED.search(line)]
            # `aim_free_cast` answers its logged asks inline.
            if rehearsed and name != "aim_free_cast" and any(LOGGED.search(line) for line in body[rehearsed[0] + 1 :]):
                twice.append(f"{os.path.relpath(path, ROOT)}:{at + 1}: {name} rehearses a question, then logs one")
    new = {n: w for n, w in rows.items() if n not in REVIEWED}
    stale = [n for n in REVIEWED if n not in rows]
    for name, where in sorted(new.items(), key=lambda r: r[1]):
        print(f"{where}: {name}")
    for name in stale:
        print(f"STALE: {name} asks now, or is gone")
    for row in twice:
        print(row)
    if "--open" in sys.argv:
        for name, where in rows.items():
            print(f"{where}: {name} — {REVIEWED.get(name)}")
    print(f"{len(rows)} arms read the decider and ask nobody, {len(new)} unreviewed, {len(stale)} stale, {len(twice)} asked twice")
    if "--gate" in sys.argv and (new or stale or twice):
        sys.exit(1)


if __name__ == "__main__":
    main()
