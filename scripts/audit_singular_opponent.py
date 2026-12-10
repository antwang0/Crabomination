#!/usr/bin/env python3
"""`PlayerRef::OpponentOf` in a one-player slot: "an opponent" read as the first live seat.

`resolve_player(OpponentOf(p))` takes the first living opponent in seat order,
so a splitter / chooser / controller / `who` naming it skips the choice a pod
needs ("an opponent separates", "under an opponent's control", "choose target
opponent"). The fan-out readers (`Selector::Player(..)`, `EachPlayerDoes { who }`)
resolve every opponent and are fine. Write `ChooseOpponentThen` + `ChosenPlayerOfSource`
(the sixty-ninth Commander run: Brilliant Ultimatum, Boneyard Parley, Coin of Fate,
Zuko, Conflicted, Endless Whispers). A row is a catalog site outside those readers.
Also a row: `RememberPlayerOnSource { who: HostileOpponent }` — "as this enters, choose an
opponent" made by the engine; `ChoosePlayerForSource { opponent: true }` asks the controller
(same headless pick: the ballot leads with the hostile seat) — and a `chooser` / `splitter` /
`picker` naming `HostileOpponent` ("an opponent chooses"): wrap the effect in
`ChooseOpponentLedBy { lead: HostileOpponent, .. }` and read `ChosenPlayerOfSource`. `--gate` exits 1 on any row.

    python3 scripts/audit_singular_opponent.py [--gate]
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent / "crabomination_catalog" / "src"
FN = re.compile(r"^(?:pub )?fn (\w+)\(", re.M)

# Reviewed: the singular read is the printed one, with the reason.
REVIEWED = {
    "bend_or_break": "\"one of their opponents of their choice\" is each separating player's pick, "
    "inside a ForEach over players; no ballot is posed per seat",
    "bounty_board": "used as `Selector::Player(their_opponents())`, the fan-out",
}


def fan_out(src, at):
    """True when the occurrence at `at` is read by a fan-out reader."""
    head = src[max(0, at - 160):at]
    if re.search(r"(Selector::)?Player\(\s*(PlayerRef::)?$", head):
        return True
    return re.search(r"EachPlayerDoes \{\s*who:\s*(PlayerRef::)?$", head) is not None


def main():
    rows = []
    for path in sorted(ROOT.rglob("*.rs")):
        src = path.read_text()
        for m in re.finditer(r"OpponentOf\(", src):
            if fan_out(src, m.start()):
                continue
            fns = [f.group(1) for f in FN.finditer(src, 0, m.start())]
            fn = fns[-1] if fns else "?"
            if fn in REVIEWED:
                continue
            line = src.count("\n", 0, m.start()) + 1
            rows.append(f"{path.relative_to(ROOT.parent.parent)}:{line}\t{fn}")
        for m in re.finditer(
            r"RememberPlayerOnSource \{\s*who: PlayerRef::HostileOpponent"
            r"|(?:chooser|splitter|picker): (?:crate::effect::)?PlayerRef::HostileOpponent",
            src,
        ):
            fns = [f.group(1) for f in FN.finditer(src, 0, m.start())]
            line = src.count("\n", 0, m.start()) + 1
            rows.append(f"{path.relative_to(ROOT.parent.parent)}:{line}\t{fns[-1] if fns else '?'} (engine pick)")
    for r in rows:
        print(r)
    print(f"# {len(rows)} singular OpponentOf site(s)")
    if "--gate" in sys.argv and rows:
        sys.exit(1)


if __name__ == "__main__":
    main()
