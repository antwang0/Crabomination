#!/usr/bin/env python3
"""Effect bodies that read a suspended ask as an answer.

`ask_seat_*` / `choose_up_to_cards` return `None` when the asked seat has a UI
(a person, or any pod bot): the effect must stop there and be re-run with the
answer. `.unwrap_or(..)` on one runs the rest of the body on a made-up answer
first, and again on the real one: Goblin Game bled every player and re-asked
forever, Phyrexian Dreadnought was sacrificed before the toll was answered,
Alaundo exiled two cards (2026-12-22, found by `CRAB_POD_SALT`).

A site passes when the chain ends in `?` / `let .. else`, or `suspend_signal` is
read within the ten lines after it.

    python3 scripts/audit_swallowed_suspend.py [--gate]
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
FN = re.compile(r"\n    (?:pub(?:\([a-z]+\))? )?fn (\w+)\b(.*?)\n    \}\n", re.S)
SWALLOW = re.compile(r"\.(unwrap_or|unwrap_or_default|unwrap_or_else|is_some_and|is_none_or)\b")

# (file, asker): read — nothing in the body changes the game on `None`.
REVIEWED = {
    ("fateshift.rs", "choose_up_to_cards"),  # a `None` skips the land play and falls out
}


def closing(s, i):
    """Index of the bracket that closes the one at `i`."""
    depth = 0
    while i < len(s):
        c = s[i]
        if c == '"':
            i += 1
            while s[i] != '"':
                i += 2 if s[i] == "\\" else 1
        elif c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return i


def main():
    src = {p: p.read_text(encoding="utf-8") for p in sorted((ROOT / "crabomination/src/game").rglob("*.rs"))}
    fns = [(m.group(1), m.group(2)) for s in src.values() for m in FN.finditer(s)]
    optional = [(n, b) for n, b in fns if "Option<" in b.split("{", 1)[0].rsplit("->", 1)[-1] and "->" in b.split("{", 1)[0]]
    asks = {n for n, b in optional if "suspend_signal = Some" in b}
    while True:
        call = re.compile(r"\.(" + "|".join(sorted(asks)) + r")\(")
        more = {n for n, b in optional if n not in asks and call.search(b)}
        if not more:
            break
        asks |= more
    rows = []
    for p, s in src.items():
        cut = s.find("#[cfg(test)]\nmod tests")
        for m in call.finditer(s if cut < 0 else s[:cut]):
            at = closing(s, m.end() - 1) + 1
            chain = re.match(r"(\s*\.\w+(?:::<[^>]*>)?\s*)", s[at:])
            swallowed = False
            while chain:
                if SWALLOW.match(chain.group(1).strip()):
                    swallowed = True
                    break
                at += chain.end()
                if at < len(s) and s[at] == "(":
                    at = closing(s, at) + 1
                chain = re.match(r"(\s*\.\w+(?:::<[^>]*>)?\s*)", s[at:])
            after = "\n".join(s[at:].split("\n", 11)[:11])
            if swallowed and "suspend_signal" not in after and (p.name, m.group(1)) not in REVIEWED:
                rows.append(f"{p.relative_to(ROOT)}:{s.count(chr(10), 0, m.start()) + 1}  {m.group(1)}")
    for r in rows:
        print(r)
    print(f"# {len(rows)} swallowed suspends over {len(asks)} asks")
    return 1 if rows and "--gate" in sys.argv else 0


if __name__ == "__main__":
    sys.exit(main())
