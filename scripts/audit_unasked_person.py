#!/usr/bin/env python3
"""A choice the engine makes for a prompting seat, person or bot alike.

`seat_prompts` is true of bots, so a function that branches on it and ranks there has picked for a person too: riot
gave everyone haste or the counter by a heuristic until 2026-12-27, a wish brought in the first card, devour ate only
tokens. A person is asked through `person_*` / `rehearsed_answer` (`game/rehearsal.rs`), a suspension or a posed
decision; then the bot's branch.

A finding: a function (or `Effect` arm) under `game/` that reads `seat_prompts` or `wants_ui` and has none of those.
`--gate` exits 1 on an unlisted one or a stale entry.
"""
import glob
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from audit_silent_pick import ARM, FN, GAME  # noqa: E402

READS = re.compile(r"seat_prompts\(|\.wants_ui")
ASKS = re.compile(
    r"person_|rehearsed_answer|ask_seat|ask_entering|asks_|suspend_signal|decide_for\(|pending_decision|poses_to_person"
    r"|decide_or_policy|decide_inline|takes_free_cast|ask_cast|posed"
)
MANA = "which source is tapped: a person taps their own"
WAITS = "leaves the ask for later (a trigger, a held question)"
KNOWS = "says who is asked"
REVIEWED = {
    "pay_with_restricted_sources": MANA,
    "auto_tap_for_cost_inner": MANA,
    "auto_tap_x_sized_sources": MANA,
    "announce_division_on_push": WAITS,
    "next_opponent_pick": WAITS,
    "rename_attached_host_to": "driven, which asks a person",
    "seat_prompts": KNOWS,
    "poses_choices": KNOWS,
    "poses_to_anyone": KNOWS,
    "seat_suspends": KNOWS,
    "picks_what_it_attacks": KNOWS,
    "trigger_mode_to_ask": KNOWS,
    "unchosen_trigger_ask": KNOWS,
    "may_pay_to_copy_onto_other_creatures": "its helper asks",
    "punisher_option_affordable": "what can be offered",
    "DistributeCountersFromSource": "`divide_now` asks",
    "LookTopMayDeployAttacking": "`may_pick_one` asks",
    "RingTempts": "`choose_up_to_cards` asks",
    "resolve_keyword_tick": WAITS,
    "process_cumulative_upkeep": WAITS,
    "process_echo": WAITS,
    "restart_game": "the seat's own setting, kept",
    "settle_multimode_trigger": WAITS,
    "pick_trigger_mode": WAITS,
    "cleanup_discard_down": WAITS,
    "pose_own_later_target": "`pose_extra_cast_target` asks",
    "next_modal_slot": WAITS,
    "choose_unchosen_mode_on_push": WAITS,
    "pay_and_cast": MANA,
    "announced_mana_value": "waits for the X `pose_cast_x` asks for",
    "cast_midway": "the same, and `ask_extra` asked for the cost",
}


def main():
    rows = {}
    for path in sorted(glob.glob(GAME + "/**/*.rs", recursive=True)):
        with open(path, encoding="utf-8") as f:
            lines = f.read().split("\n")
        lines = lines[: next((i for i, line in enumerate(lines) if "mod tests" in line), len(lines))]
        heads = [(i, m.group(1)) for i, line in enumerate(lines) if (m := FN.match(line))]
        spans = []
        for (at, name), (end, _) in zip(heads, heads[1:] + [(len(lines), "")]):
            if name.startswith("run_effects_"):
                arms = [(i, m.group(1)) for i in range(at, end) if (m := ARM.match(lines[i]))]
                spans += [(a, b, n) for (a, n), (b, _) in zip(arms, arms[1:] + [(end, "")])]
            else:
                spans.append((at, end, name))
        for at, end, name in spans:
            body = "\n".join(line for line in lines[at:end] if not line.lstrip().startswith("//"))
            if READS.search(body) and not ASKS.search(body):
                rows[name] = f"{os.path.relpath(path, GAME)}:{at + 1}"
    new = {n: w for n, w in rows.items() if n not in REVIEWED}
    stale = [n for n in REVIEWED if n not in rows]
    for name, where in new.items():
        print(f"{where}: {name}")
    for name in stale:
        print(f"STALE: {name} asks now, or is gone")
    print(f"{len(rows)} prompt and ask no person, {len(new)} unreviewed, {len(stale)} stale")
    if "--gate" in sys.argv and (new or stale):
        sys.exit(1)


if __name__ == "__main__":
    main()
