#!/usr/bin/env python3
"""Which asks use the SINGLE-slot resume channel inside a loop.

There are two resume channels. `scratch.resolution_answer_log` is a `Vec`
indexed by the arm's own `cursor`, so an arm can hold one answer per ask;
`scratch.stashed_resolution_answer` is ONE slot with no index, so it can hold
exactly one, for exactly one ask.

An arm that asks inside a loop therefore may not use the single slot. The
failure is not a dropped answer — it is worse. The arm re-runs from the top on
every resume, the FIRST iteration's ask takes the slot, and the answer it finds
there belongs to whichever later iteration actually suspended. `Words of Wind`
(`PlayerReturnsPermanentsToHand`, `EachPlayer`) did exactly that: seat 0's ask
swallowed seat 1's card picks, none of which are seat 0's cards, and the
forced-pick shortfall auto-filled the difference — so seat 0 bounced another of
its own permanents on every round trip and emptied its board while seat 1 was
still being asked (ENGINE_BACKLOG's sixteenth find).

This walks the engine for single-slot asks and reports the ones lexically inside
a `for` / `while` / `loop` in the same function or match arm. A hit is a defect
unless the loop provably runs at most once, which is what the allowlist below
records — with the reason, because "it happens to resolve to one player today"
is a property of the CATALOG, not of the code, and a new card can end it.

The cursor-indexed helpers (`ask_seat_bool`, `ask_seat_amount`,
`ask_seat_cards_logged`, `ask_seat_option`) are the fix and are not flagged.

Reading at the seventeenth pass: **1 single-slot ask in a loop, 1 allowlisted,
0 unexplained.** It flags `PlayerReturnsPermanentsToHand` on the tree before the
sixteenth find's fix, which is the check that it checks anything.

**Injection (eighteenth pass):** adding a single-slot `ask_seat_cards(` inside
`PlayersMayAccept`'s `for p in self.resolve_players(..)` takes this 1 / 1
allowlisted / 0 unexplained -> 2 / 1 / **1 unexplained**. A gate that cannot
fail is worse than no gate; this one can.


**Second check (2026-09-25):** a *logged* ask (`ask_seat_target_logged`,
`ask_seat_bool`, …) is safe in a loop only if the loop STOPS when it returns
`None` — `None` is the suspend, and asking on for the next seat overwrites the
parked ask. `destroy_one_per_opponent` (Ultimate Magic: Meteor) asked on and
an 8-seat pod answered 7,741 asks in one game. The check reads the statement
the ask sits in for a `return` / `?` on the `None` path; it flags that
function on the tree before its fix.

    python3 scripts/audit_stash_in_loop.py [--gate]
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Every way an arm reaches the single-slot channel.
SINGLE_SLOT = (
    "take_opt_scratch!(self.stashed_resolution_answer)",
    "self.ask_seat_cards(",
    "self.choose_up_to_cards(",
    "self.choose_exactly_cards(",
)

# path:line -> why the loop around it runs at most once.
KNOWN = {
    "crabomination/src/game/effects/mod.rs:MayRepeat": (
        "the repeat ask's own continuation is a `MayDo` that consumes the slot "
        "itself, so the loop never re-runs this arm"
    ),
    "crabomination/src/game/effects/mod.rs:EachPlayerMayPutPermanentFromHand": (
        "the parked continuation carries the asking seat (`step`), so a resume "
        "starts at the seat that was asked"
    ),
    "crabomination/src/game/effects/mod.rs:ExileChosenFromHandOrGraveyard": (
        "`who` is one player on every card (You / Target(0)); a multi-seat `who` "
        "needs `ask_seat_cards_logged`"
    ),
}


def indent(line: str) -> int:
    return len(line) - len(line.lstrip())


def enclosing_loop(lines, i):
    """The `for`/`while`/`loop` header above line `i` in the same arm, if any."""
    cur = indent(lines[i])
    j = i - 1
    while j >= 0:
        line = lines[j]
        if not line.strip():
            j -= 1
            continue
        k = indent(line)
        if k < cur:
            head = line.strip()
            if head.startswith(("for ", "while ", "loop {")):
                return j + 1, head
            # A match arm, a closure or a fn body starts a fresh scope: stop.
            if "=> {" in head or re.match(r"(pub(\(crate\))? )?fn ", head):
                return None
            cur = k
        j -= 1
    return None


def nearest_name(lines, i):
    """The `Effect::Variant` arm or `fn` this line sits in — the report's key."""
    j = i
    while j >= 0:
        m = re.search(r"Effect::([A-Za-z0-9_]+)", lines[j])
        if m and "=>" in lines[j]:
            return m.group(1)
        m = re.match(r"\s*(?:pub(?:\((?:crate|super)\))? )?fn ([a-z0-9_]+)", lines[j])
        if m:
            return m.group(1)
        j -= 1
    return "?"


LOGGED = (
    "self.ask_seat_target_logged(",
    "self.ask_seat_bool(",
    "self.ask_seat_amount(",
    "self.ask_seat_cards_logged(",
    "self.ask_seat_option(",
)

# path:fn -> why a `None` from a logged ask in that loop needn't stop it.
LOGGED_KNOWN: dict = {}


def stops_on_none(lines, i):
    """True when the statement holding the ask at line `i` returns (or `?`s)
    on `None`: `let Some(..) = ask(..) else { return .. }`, `ask(..)?`, or a
    `None => return` arm."""
    start = i
    while start > 0 and not re.match(r"\s*(let |if let |match |while let )", lines[start]) and \
            lines[start - 1].rstrip().endswith((",", "(", "=")):
        start -= 1
    window = "\n".join(lines[start:i + 25])
    # The ask's statement ends at the first `;` at or below its indent.
    end = window.find(";")
    stmt = window if end < 0 else window[: end + 1]
    return bool(re.search(r"else\s*\{\s*(return|break|continue)", window[: end + 60] if end >= 0 else window)
                or else_block_ends_in_exit(window)
                or re.search(r"\)\?", stmt)
                or re.search(r"None\s*=>\s*(\{\s*)?return", window))


def else_block_ends_in_exit(window):
    """`let Some(..) = ask(..) else { <rewrap the park>; return .. };` — the
    `else` block does some work first (re-binding the parked continuation)
    and then leaves: its last statement is a `return` / `break` / `continue`."""
    m = re.search(r"\belse\s*\{", window)
    if not m:
        return False
    depth, j = 1, m.end()
    while j < len(window) and depth:
        depth += {"{": 1, "}": -1}.get(window[j], 0)
        j += 1
    if depth:
        return False
    body = window[m.end(): j - 1].strip().rstrip(";").strip()
    last = body.rsplit(";", 1)[-1].strip()
    return bool(re.match(r"(return|break|continue)\b", last))


def main() -> int:
    logged_flags = []
    # Every engine file: a per-seat ask loop can live in any module.
    for rel in sorted(str(q.relative_to(ROOT)) for q in (ROOT / "crabomination/src/game").rglob("*.rs")):
        path = ROOT / rel
        if not path.exists():
            continue
        lines = path.read_text().split("\n")
        for i, line in enumerate(lines):
            if not any(p in line for p in LOGGED):
                continue
            if not enclosing_loop(lines, i):
                continue
            name = nearest_name(lines, i)
            if f"{rel}:{name}" in LOGGED_KNOWN or stops_on_none(lines, i):
                continue
            logged_flags.append((rel, i + 1, name))
    print(f"{len(logged_flags)} logged ask(s) in a loop that ask on past a suspend")
    for rel, ln, name in logged_flags:
        print(f"  FLAG {rel}:{ln}  in {name}")
    print()
    hits, unexplained = [], []
    for rel in sorted(str(q.relative_to(ROOT)) for q in (ROOT / "crabomination/src/game").rglob("*.rs")):
        path = ROOT / rel
        lines = path.read_text().split("\n")
        for i, line in enumerate(lines):
            if not any(p in line for p in SINGLE_SLOT):
                continue
            loop = enclosing_loop(lines, i)
            if not loop:
                continue
            name = nearest_name(lines, i)
            key = f"{rel}:{name}"
            hits.append((rel, i + 1, name, loop))
            if key not in KNOWN:
                unexplained.append((rel, i + 1, name, loop))

    print(f"{len(hits)} single-slot ask(s) inside a loop, "
          f"{len(hits) - len(unexplained)} allowlisted, {len(unexplained)} unexplained\n")
    for rel, ln, name, (loop_ln, head) in hits:
        key = f"{rel}:{name}"
        mark = "ok  " if key in KNOWN else "FLAG"
        print(f"  {mark} {rel}:{ln}  in {name}")
        print(f"       loop at {loop_ln}: {head[:78]}")
        if key in KNOWN:
            print(f"       why: {KNOWN[key]}")
        print()
    if unexplained:
        print("A loop over seats may not ask through the single-slot channel: use "
              "`ask_seat_cards_logged` / `ask_seat_bool` (cursor-indexed), and keep "
              "the mutations after every ask.")
    return 1 if (unexplained or logged_flags) and "--gate" in sys.argv else 0


if __name__ == "__main__":
    sys.exit(main())
