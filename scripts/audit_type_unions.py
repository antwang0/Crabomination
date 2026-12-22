#!/usr/bin/env python3
"""Type unions a card's body dropped (a bug-class scanner, like
`audit_effect_oracle.py`): Oracle names "creature or Vehicle" and the body
never says Vehicle, or "player or planeswalker" and the body never says
Planeswalker (nor `target_any`).

2026-10-09 it found Fire Nation Engineer's raid counter, Gas Guzzler's
sacrifice and Agonasaur Rex's cycle counters (creature-only), and Lava Spike,
Skullcrack, Viashino Pyromancer and Telim'Tor's Darts (player-only). A row is
a lead: read the card first.

    python3 scripts/audit_type_unions.py [--gate]
"""
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import audit_effect_oracle as a  # noqa: E402

# (Oracle phrase, body tokens that cover it). A body is the factory plus the
# same-file helpers it names (`player_or_walker()`).
CHECKS = [
    (r"creatures? (?:and/)?or Vehicles?|Vehicles? (?:and/)?or creatures?", ("Vehicle",)),
    (r"target (?:player|opponent) or planeswalker", ("R::Planeswalker", "Requirement::Planeswalker", "CardType::Planeswalker)",
                                                     "target_any", "any_target", "OrPlaneswalker", "DamageTargetPlayerMayRedirect")),
]
HELPER = re.compile(r"\n(?:pub(?:\([a-z]+\))? )?fn (\w+)")

# card slug -> why the row is right as it ships.
REVIEWED = {
    "frilled_deathspitter",  # frozen cube pool: the fix waits for the next net retrain (TODO)
}


def main():
    low = a.oracle_index()
    rows = []
    for f in sorted((a.ROOT / "crabomination_catalog" / "src").rglob("*.rs")):
        t = f.read_text(encoding="utf-8")
        helpers = {m.group(1): m.start() for m in HELPER.finditer(t)}
        for m in re.finditer(r"\npub fn ([a-z0-9_]+)\(\) -> CardDefinition", t):
            fn = m.group(1)
            code = re.sub(r"//[^\n]*", "", a.own_body(t, m.start()))
            names = [n for n in re.findall(r'"([^"]+)"', code) if a.slug(n) == fn]
            o = low.get(names[0].lower()) if names else None
            if not o or fn in REVIEWED:
                continue
            seen = {fn}
            for _ in range(2):
                for h in re.findall(r"\b([a-z_][a-z0-9_]*)\(", code):
                    if h in helpers and h not in seen:
                        seen.add(h)
                        code += re.sub(r"//[^\n]*", "", a.own_body(t, helpers[h]))
            for phrase, tokens in CHECKS:
                if not re.search(phrase, o, re.I) or any(k in code for k in tokens):
                    continue
                hit = re.search(rf"[^.\n]*(?:{phrase})[^.\n]*", o, re.I).group(0)
                rows.append(f"{fn} | {f.relative_to(a.ROOT)} | {hit.strip()[:140]}")
    print("\n".join(rows))
    print(f"# {len(rows)} rows")
    return 1 if rows and "--gate" in sys.argv else 0


if __name__ == "__main__":
    sys.exit(main())
