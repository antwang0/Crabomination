#!/usr/bin/env python3
"""CR 603.10a / 614: permanents that die as one event die together.

A loop that calls `sacrifice_by` / `sacrifice_one` / `destroy_permanent` once per
victim lets the earlier deaths miss a replacer or a doubler that dies later in the
same event (Kalitas, Teysa, Mikaeus). `destroy_together` / `sacrifice_together` /
`sacrifice_group` order the group and close it. This lists the `for` loops in the
engine whose body moves the loop's own victim with nothing but a guard around it.

    scripts/audit_death_loops.py          # every loop
    scripts/audit_death_loops.py --gate   # exit 1 on one not in REVIEWED
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
GAME = ROOT / "crabomination" / "src" / "game"
CALL = re.compile(r"self\.(sacrifice_by|sacrifice_one|destroy_permanent)\(")
LOOP = re.compile(r"^(\s*)for (.+?) in (.*)\{\s*$")
# (file, enclosing fn) -> why the loop is not one event, or closes the group itself.
REVIEWED = {
    ("effects/mod.rs", "run_effect_body", "for &cid in &picked {"): "a payoff resolves after each sacrifice",
    (
        "mod.rs",
        "process_attacking_token_cleanup",
        "for (id, kind) in std::mem::take(&mut self.attacking_token_cleanup) {",
    ): "one delayed trigger per maker; mobilize's Warriors govern nothing",
    (
        "stack.rs",
        "check_state_based_actions_pass",
        "for (id, ctrl) in sacrifice_when {",
    ): "CR 603.8 state triggers, one per permanent",
}


def loops(path):
    lines = path.read_text().split("\n")
    fn = "?"
    for i, line in enumerate(lines):
        m = re.match(r"\s*(?:pub(?:\([a-z]+\))? )?fn (\w+)", line)
        if m:
            fn = m.group(1)
        m = LOOP.match(line)
        if not m:
            continue
        indent = m.group(1)
        end = next((j for j in range(i + 1, len(lines)) if lines[j].startswith(indent + "}")), None)
        if end is None:
            continue
        body = lines[i + 1 : end]
        calls = [b for b in body if CALL.search(b)]
        names = set(re.findall(r"[a-z_]\w*", m.group(2)))
        if calls and any(names & set(re.findall(r"\w+", c.split("(", 1)[1])) for c in calls):
            tail = "\n".join(lines[end + 1 : end + 4])
            if "close_death_group()" not in tail:
                yield fn, i + 1, line.strip()


def main():
    bad = 0
    seen = set()
    for path in sorted(GAME.rglob("*.rs")):
        rel = str(path.relative_to(GAME))
        for fn, no, text in loops(path):
            why = REVIEWED.get((rel, fn, text))
            seen.add((rel, fn, text))
            if "--gate" in sys.argv and why:
                continue
            bad += not why
            print(f"{rel}:{no} {fn}: {text}{'  -- ' + why if why else ''}")
    for key in REVIEWED.keys() - seen:
        bad += 1
        print("stale REVIEWED entry:", key)
    return 1 if "--gate" in sys.argv and bad else 0


if __name__ == "__main__":
    sys.exit(main())
