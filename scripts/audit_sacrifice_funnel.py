#!/usr/bin/env python3
"""Effect-side sacrifices that skip Sigarda, Host of Herons' shield.

"Spells and abilities your opponents control can't cause you to sacrifice
permanents" (2018-12-07 rulings: forced or offered, it just doesn't happen).
The guard sat in `Effect::Sacrifice` and Winnow only, so ~20 forced-sacrifice
resolvers skipped it (seventy-seventh pass). Every resolver under
`crabomination/src/game/effects/` now sacrifices through `sacrifice_by(ctx, ..)`;
a bare `sacrifice_one(` there is a finding unless allowlisted below, and so is
a resolver that sacrifices by hand (pushes `PermanentSacrificed`) without asking
`sacrifice_shielded` (SacrificeHalf and Living End did). Costs and
rules-driven sacrifices outside `effects/` keep `sacrifice_one`. No input:

    python3 scripts/audit_sacrifice_funnel.py [--gate]
"""

import glob
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# (file, enclosing fn) -> reason
ALLOW = {
    ("mod.rs", "sacrifice_by"): "the funnel itself",
    ("shed_counters.rs", "sacrifice_group"): "the group form of `sacrifice_one`, for costs and rules",
    ("commander.rs", "apply_devour_etb"): "devour: the creature's own replacement, no opponent's effect",
}
FN = re.compile(r"^\s*(?:pub(?:\([a-z]+\))? )?fn (\w+)", re.M)
OWNER = re.compile(r"^ {12}(?:e @ \()?Effect::(\w+)|^\s*(?:pub(?:\([a-z]+\))? )?fn (\w+)", re.M)
EMIT = re.compile(r"events\.push\(GameEvent::PermanentSacrificed \{")
# Hand-rolled sacrifices of the resolver's own controller's permanents.
HAND_ROLLED_OK = {"sacrifice_one": "the funnel", "Forage": "the controller's own cost"}


def main():
    rows = []
    for path in sorted(glob.glob(os.path.join(ROOT, "crabomination/src/game/effects/*.rs"))):
        src = open(path, encoding="utf-8").read()
        base = os.path.basename(path)
        for m in re.finditer(r"self\.sacrifice_one\(", src):
            fns = [f.group(1) for f in FN.finditer(src, 0, m.start())]
            owner = fns[-1] if fns else "?"
            if (base, owner) in ALLOW:
                continue
            rows.append(f"- {os.path.relpath(path, ROOT)}:{src[:m.start()].count(chr(10)) + 1}  in fn {owner}")
        for m in EMIT.finditer(src):
            owners = list(OWNER.finditer(src, 0, m.start()))
            if not owners:
                continue
            o = owners[-1]
            name = o.group(1) or o.group(2)
            if name in HAND_ROLLED_OK or "sacrifice_shielded" in src[o.start() : m.start()]:
                continue
            rows.append(f"- {os.path.relpath(path, ROOT)}:{src[:m.start()].count(chr(10)) + 1}  hand-rolled in {name}")
    print("\n".join(rows))
    print(f"\n{len(rows)} effect-side sacrifices outside `sacrifice_by`")
    return 1 if ("--gate" in sys.argv and rows) else 0


if __name__ == "__main__":
    sys.exit(main())
