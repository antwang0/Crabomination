#!/usr/bin/env python3
"""Engine reads of a permanent's PRINTED static list that skip the strip gate.

CR 113.10b / 613.1f: a permanent that lost all abilities (Humility, Turn to
Frog, Dress Down) has no static abilities left. The layer gather drops a
stripped source's layer-6+ effects itself, but a rules-modifying static read
at a funnel (`matches!(sa.effect, StaticEffect::X)` over
`c.definition.static_abilities`) sees the printed list. The hundred-third run
found a frogged Corpsejack Menace still doubling counters, Melira still
stopping poison, Platinum Angel still saving its controller, Kalitas still
exiling. The safe reads: `GameState::active_static` / `static_active_is` /
`active_static_where` (gates peeled, strip asked), `live_statics(c)` (the raw
list, empty once stripped), `seat_static_sources` / `all_static_sources`, and
`player_has_static`.

A site here is a line naming `static_abilities` with a `StaticEffect::` match
within five lines and none of those safe reads. Many are fine (a card-shape
predicate, a self-static read from hand, the layer gather), so this is a
ratchet, not a list of bugs: a NEW raw read fails the gate; convert it, or
raise FLOOR in the same commit with the reason.

Run: `python3 scripts/audit_strip_reads.py [--gate] [--list]`
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SAFE = re.compile(r"stripped_permanents|active_static|static_active_is|live_statics|lost_all_abilities|player_has_static")

# The enum, or the `use StaticEffect as SE` / `as S` aliases of it.
NAMES = re.compile(r"StaticEffect::|\bSE?::[A-Z]")


def sites():
    for p in sorted((ROOT / "crabomination/src").rglob("*.rs")):
        lines = p.read_text(encoding="utf-8").split("\n")
        for i, line in enumerate(lines):
            if "static_abilities" not in line or SAFE.search(line):
                continue
            win = "\n".join(lines[i : i + 6])
            if SAFE.search(win) or not NAMES.search(win):
                continue
            yield f"{p.relative_to(ROOT)}:{i + 1}"


# 117: `server/aura_host.rs::is_redirect_aura` reads a Pariah card being cast
# from hand (a card-shape predicate; no permanent, nothing to strip).
# 119: `game/enchanted_control.rs` (CR 613.6 — Control Magic applied in layer 2
# before layer 6 strips it) and `bot.rs::is_beneficial_aura` (a card shape).
# 120: `on_left_battlefield` (Titania's Song starts in layer 4: CR 613.6).
# 124: `library_top_playable` (the library's top card), `note_covercast` (cards
# in a hand, a graveyard, on the stack), `noncombat_damage_bonus_for` (the
# spell resolving) and `declare_attackers`'s "does it count its attacks" shape.
# 125: `sideboard.rs` asks what a card in a decklist does, not a permanent.
# 146: the `SE::` / `S::` aliases are read too (2026-12-25): `zone.rs`'s lane
# predicates and their kin over-approximate a definition, the off-battlefield
# type grants apply in layer 4 (CR 613.6), the rest are `#[cfg(test)]` walks.
# 147: Saw in Half's halved token drops the copied CDA from its own definition.
# 148: `bot.rs::host_gains`, the shape of an Aura being cast.
# 148: `reduction_fodder` reads the cost line of a card in hand, 2026-12-26.
# 148, 149 before: `sba_board_walk`, whose memo a strip doesn't touch: live reads there went stale, 2026-12-27.
FLOOR = 148


def main():
    found = list(sites())
    if "--list" in sys.argv:
        print("\n".join(found))
    n = len(found)
    if n > FLOOR:
        print(f"FAIL: {n} raw static reads > floor {FLOOR} — a new read skips the CR 113.10b strip; use live_statics / active_static")
        sys.exit(1 if "--gate" in sys.argv else 0)
    print(f"ok: {n} raw static reads (floor {FLOOR}){' — lower FLOOR' if n < FLOOR else ''}")


if __name__ == "__main__":
    main()
