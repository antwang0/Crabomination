#!/usr/bin/env python3
"""Board walks that read a permanent's printed statics or attachment triggers and
never ask whether it lost its abilities (CR 113.10b / 613.1f).

A row is a function in `crabomination/src/game` that names
`.definition.static_abilities`, or an attachment's / soulbond half's
`triggered_abilities`, with no strip check in its body. Read them through
`live_statics` / `active_static*` / `live_triggers` / `live_bonus` /
`live_soulbond_bonus`, or list the function in REVIEWED with the reason.
The layer gather is exempt: it drops a stripped source itself, and an effect
that starts in an earlier layer outlives the strip (CR 613.6).

    python3 scripts/audit_stripped_reads.py [--gate]

The runtime half is `meta_sweep muted` and `textless`.
"""

import re
import sys
from pathlib import Path

GAME = Path(__file__).resolve().parent.parent / "crabomination/src/game"
READ = re.compile(r"\.definition\s*\.static_abilities|\bbonus\s*\.triggered_abilities")
LIVE = re.compile(r"live_|active_static|static_active|statics_live|lost_all_abilities|strip")
FN = re.compile(r"^(\s*)(?:pub(?:\([a-z]+\))? )?(?:const )?fn (\w+)")

ARM = re.compile(r"^            (?:\| )?Effect::(\w+)")

SCAN = "a presence gate or mask, over-approximate on purpose"
CARD = "asks a card that isn't on the battlefield, or one definition"
LAYER4 = "a type or control change starts before layer 6 (CR 613.6)"
REVIEWED = {
    "note_covercast": CARD,
    "reduction_fodder": CARD,
    "attack_static_scan": SCAN,
    "carries_cost_static": SCAN,
    "cast_cost_scan": SCAN,
    "grants_nothing": SCAN,
    "grants_nothing_slow": SCAN,
    "mint_reads_co_arrivals": SCAN,
    "prevent_static_scan": SCAN,
    "goaders": SCAN,  # `board_goads` asks
    "sba_board_walk": SCAN,  # memoized on the zone's writes, which a strip isn't; the sweep behind the flag asks
    "stopped_by": SCAN,  # a dry run without them does
    "Learn": CARD,
    "entry_cost": CARD,
    "has_entry_cost": CARD,
    "off_battlefield_pt": CARD,
    "card_off_battlefield_gains_land_type": LAYER4,
    "on_left_battlefield": LAYER4,  # Titania's Song
    "off_battlefield_card_type_adds": LAYER4,
    "off_battlefield_type_grants": LAYER4,
    "sync_enchanted_control": LAYER4,
    "end_lost_control_grants": "a lost grant is forgotten, stripped or not",
}


def functions(text):
    """(name, line, body) for every `fn` at item or impl level."""
    lines = text.split("\n")
    starts = [(i, m) for i, line in enumerate(lines) if (m := FN.match(line)) and len(m.group(1)) <= 4]
    for k, (i, m) in enumerate(starts):
        end = starts[k + 1][0] if k + 1 < len(starts) else len(lines)
        close = m.group(1) + "}"
        for j in range(i, end):
            if lines[j] == close:
                end = j + 1
                break
        parts = [(i, m.group(2))]
        if m.group(2).startswith("run_effects_"):
            # An effect's arm is a function of its own here.
            parts += [(j, a.group(1)) for j in range(i, end) if (a := ARM.match(lines[j]))]
        for (at, name), (stop, _) in zip(parts, parts[1:] + [(end, "")]):
            yield name, at + 1, "\n".join(x for x in lines[at:stop] if not x.lstrip().startswith("//"))


def main():
    rows = []
    for path in sorted(GAME.rglob("*.rs")):
        text = path.read_text().split("\n#[cfg(test)]\nmod ")[0]
        for name, line, body in functions(text):
            if READ.search(body) and not LIVE.search(body) and name not in REVIEWED and "gather" not in name:
                rows.append(f"{path.relative_to(GAME)}:{line}\t{name}")
    print("\n".join(rows))
    print(f"# {len(rows)} rows")
    if "--gate" in sys.argv and rows:
        sys.exit(1)


if __name__ == "__main__":
    main()
