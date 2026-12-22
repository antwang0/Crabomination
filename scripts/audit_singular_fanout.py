#!/usr/bin/env python3
"""Catalog sites that hand a FAN-OUT `PlayerRef` to an effect arm that
resolves it SINGULARLY.

`GameState::resolve_player` answers a fan-out ref (`EachOpponent`,
`EachPlayer`, `EachTeammate`, …) with the **first seat of its set** and drops
the rest, silently. That is exact while the set holds one player — which is
what `EachOpponent` is in a duel, and why this class hides in a two-player
engine — and it is a defect the moment the set holds two:

* a printed "choose an opponent" becomes "the first opponent by seat index",
  so the table's seating makes a choice the card gives its controller
  (`RememberPlayerOnSource`, eight cards, fixed 2026-09-19);
* a printed "each player searches their library" searches seat 0's and
  nobody else's (`Search { who: EachPlayer }`, fixed earlier).

`resolve_player` carries a `debug_assert!` for exactly this, so the defect is
loud *when a game actually reaches the arm*. The gap this script closes is
coverage: the assertion only fires for cards a pod game plays, and the pod
decks are eight lists.

How it reads the pair:

1. **The singular arms.** Every `Effect::Name { … who … } =>` arm in
   `game/effects/mod.rs` whose body calls `self.resolve_player(who`. The arm
   is delimited by the next `Effect::` arm head at the same indent.
2. **The fan-out sites.** Every `Effect::Name { … who: PlayerRef::<fan-out>`
   in the catalog, for a `Name` from (1).

3. **The query half.** `Value::Name` / `Predicate::Name` arms in
   `game/effects/eval.rs`, the same way (Bargaining Table read the first
   opponent's hand). An arm that special-cases a fan-out ref before the
   singular read (`matches!(who, .. EachPlayer)`) is exempt.

⚠ Two limits, both shared with every name-keyed script here. An arm that
resolves `who` singularly *behind a guard* that can only hold one seat is
still reported (there is no such arm today). And a catalog site that reaches
the effect through a helper taking the ref as a parameter is not seen —
`grep` for the helper if a count moves without a card moving.

Run: `python3 scripts/audit_singular_fanout.py [--gate]`
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
EFFECTS = ROOT / "crabomination/src/game/effects/mod.rs"
EVAL = ROOT / "crabomination/src/game/effects/eval.rs"
CATALOG = ROOT / "crabomination_catalog/src"

# `PlayerRef::is_fan_out`'s list, kept in sync by the test that reads it.
FAN_OUT = [
    "EachOpponent",
    "EachOpponentExceptTriggerer",
    "OpponentsWhoVotedDifferently",
    "EachPlayer",
    "EachPlayerWithoutMaxSpeed",
    "EachTeammate",
    "EachPlayerExceptControllerOf",
]

ARM_HEAD = re.compile(r"^(\s*)Effect::(\w+)\s*[{(]", re.M)

# The SELECTOR half of the same class: an arm that takes its `who` as a
# `Selector` and consumes only the first entity. `Selector::Player(<fan-out>)`
# in such a field has the identical failure — exact in a duel, first seat in a
# pod. Detected the same way, matched against a different spelling.
SELECTOR_CONSUMED_SINGLY = (
    "resolve_selector(who, ctx).into_iter().next()",
    "resolve_selector(who, ctx).first()",
)

# Sites left on a fan-out ref ON PURPOSE, each with the reason and what it is
# waiting on. `--gate` fails on anything outside this list, and on an entry
# whose site is gone (a stale allowlist hides the next regression).
ALLOWLIST: dict[tuple[str, str], str] = {}


def helper_bodies():
    """{fn name: body} over the effects module, so an arm that hands its fields
    to a helper (`run_separate_into_piles(.., splitter, chooser, ..)`) is
    read through it."""
    out = {}
    for path in sorted(EFFECTS.parent.glob("*.rs")):
        src = path.read_text()
        heads = [(m.start(), m.group(1)) for m in re.finditer(r"^\s*(?:pub(?:\(crate\))? )?fn (\w+)", src, re.M)]
        for i, (start, name) in enumerate(heads):
            stop = heads[i + 1][0] if i + 1 < len(heads) else len(src)
            out[name] = src[start:stop]
    return out


def singular_arms():
    """{effect name: {field}} for arms that resolve a `PlayerRef` field
    singularly — `who`, and any other field (a pile's `splitter` /
    `chooser`), directly or through a helper the arm calls."""
    src = EFFECTS.read_text()
    helpers = helper_bodies()
    heads = [(m.start(), m.group(2)) for m in ARM_HEAD.finditer(src)]
    out = {}
    for i, (start, name) in enumerate(heads):
        stop = heads[i + 1][0] if i + 1 < len(heads) else len(src)
        body = src[start:stop]
        pat = body[: body.find("=>")] if "=>" in body else ""
        fields = set(re.findall(r"\b([a-z_][a-z0-9_]*)\b", pat[pat.find("{") + 1 :])) if "{" in pat else set()
        hit = set()
        for f in fields:
            single = rf"self\.resolve_player\(&?{f}\b"
            if re.search(rf"self\.resolve_players\(&?{f}\b", body):
                continue
            if re.search(single, body):
                hit.add(f)
                continue
            # A helper the arm hands `f` to BY NAME, resolving it singularly.
            for m in re.finditer(r"self\.(\w+)\(([^;]*?)\)", body, re.S):
                if re.search(rf"\b{f}\b", m.group(2)) and re.search(single, helpers.get(m.group(1), "")):
                    hit.add(f)
        if hit:
            out.setdefault(name, set()).update(hit)
    return out


def singular_selector_arms():
    """{effect name} for arms whose `who: Selector` is consumed first-only."""
    src = EFFECTS.read_text()
    heads = [(m.start(), m.group(2)) for m in ARM_HEAD.finditer(src)]
    out = set()
    for i, (start, name) in enumerate(heads):
        stop = heads[i + 1][0] if i + 1 < len(heads) else len(src)
        body = src[start:stop]
        if any(pat in body for pat in SELECTOR_CONSUMED_SINGLY):
            out.add(name)
    return out


def effect_bodies(src, names):
    """(name, start, body) for each `Effect::Name { … }` literal in `src`
    whose name is in `names`, the body cut at its matching brace."""
    for m in re.finditer(r"Effect::(\w+)\s*\{", src):
        if m.group(1) not in names:
            continue
        depth, i = 0, m.end() - 1
        while i < len(src):
            depth += {"{": 1, "}": -1}.get(src[i], 0)
            if depth == 0:
                break
            i += 1
        yield m.group(1), m.start(), src[m.end() : i]


def top_level_fields(body):
    """`(field, value-start)` for each `field:` at nesting depth 0."""
    depth = 0
    for m in re.finditer(r"[{}()\[\]]|\b([a-z_][a-z0-9_]*):(?!:)", body):
        t = m.group(0)
        if t in "{([":
            depth += 1
        elif t in "})]":
            depth -= 1
        elif depth == 0 and m.group(1):
            yield m.group(1), m.end()


def fan_out_sites(arms, selector_names=frozenset()):
    """[(effect, ref, file, line)] for catalog sites filling a singularly
    resolved field (`who`, a pile's `chooser`, …) with a fan-out ref. Only the
    effect's OWN fields count: `from: Selector::CardsInZone { who: EachPlayer }`
    fans out by itself (Cemetery Illuminator's `MoveChosen`)."""
    refs = "|".join(FAN_OUT)
    player = re.compile(rf"\s*PlayerRef::({refs})\b")
    selector = re.compile(rf"\s*Selector::Player\(PlayerRef::({refs})\b")
    hits = []
    for path in sorted(CATALOG.rglob("*.rs")):
        src = path.read_text()
        for name, start, body in effect_bodies(src, set(arms) | set(selector_names)):
            for field, at in top_level_fields(body):
                m = None
                if field in arms.get(name, ()):
                    m = player.match(body, at)
                if m is None and field == "who" and name in selector_names:
                    m = selector.match(body, at)
                if m:
                    line = src[: start].count("\n") + 1
                    hits.append((name, m.group(1), path.relative_to(ROOT), line))
    return hits


def singular_queries():
    """{"Value::X" / "Predicate::X"} whose arm resolves its seat singularly."""
    out = set()
    src = EVAL.read_text()
    heads = list(re.finditer(r"^            (Value|Predicate)::(\w+)\b[^\n]*", src, re.M))
    for i, m in enumerate(heads):
        stop = heads[i + 1].start() if i + 1 < len(heads) else len(src)
        body = src[m.start() : stop]
        if "self.resolve_player(" in re.sub(r"\s+", "", body) and not re.search(r"matches!\(who,", body):
            out.add(f"{m.group(1)}::{m.group(2)}")
    return out


def fan_out_queries(names):
    """[(query, ref, file, line)] for catalog literals giving one a fan-out."""
    refs = "|".join(FAN_OUT)
    site = re.compile(
        rf"\b((?:Value|Predicate)::\w+)\s*(?:\(|\{{\s*who:)\s*(?:crate::effect::)?PlayerRef::({refs})\b"
    )
    hits = []
    for path in sorted(CATALOG.rglob("*.rs")):
        src = path.read_text()
        for m in site.finditer(src):
            if m.group(1) in names:
                hits.append((m.group(1), m.group(2), path.relative_to(ROOT), src[: m.start()].count("\n") + 1))
    return hits


FN_HEAD = re.compile(r"^(?:pub )?fn (\w+)\(")


def factory_at(path, line):
    """The factory IDENT whose body holds `line`.

    The ident, not the printed name: every other script here keys on the first
    string literal in the body, and a body that ends in `..creature("Name", …)`
    rather than opening with a `name:` field is then filed under the PREVIOUS
    factory's name. Longhorn Firebeast came back as "Gurzigost".
    """
    src = (ROOT / path).read_text().split("\n")
    name = "?"
    for text in src[:line]:
        m = FN_HEAD.match(text)
        if m:
            name = m.group(1)
    return name


def main():
    gate = "--gate" in sys.argv[1:]
    names = singular_arms()
    sel_names = singular_selector_arms()
    queries = singular_queries()
    hits = fan_out_sites(names, sel_names) + fan_out_queries(queries)
    print(
        f"{len(names)} effect arms resolve a PlayerRef field singularly, "
        f"{len(sel_names)} more consume a `who: Selector` first-only; "
        f"{len(queries)} value/predicate arms do."
    )
    unexpected, seen = [], set()
    for effect, ref, path, line in sorted(hits, key=lambda h: (h[0], str(h[2]), h[3])):
        card = factory_at(path, line)
        key = (effect, card)
        mark = "ok " if key in ALLOWLIST else "NEW"
        if key in ALLOWLIST:
            seen.add(key)
        else:
            unexpected.append((effect, ref, path, line, card))
        print(f"  {mark} {effect} <- PlayerRef::{ref}   {card}   {path}:{line}")
    stale = sorted(set(ALLOWLIST) - seen)
    print(f"\n{len(hits)} catalog sites hand one a fan-out ref: "
          f"{len(unexpected)} unexpected, {len(stale)} stale allowlist entries.")
    if not gate:
        for (effect, card), why in sorted(ALLOWLIST.items()):
            print(f"\n  allowed: {effect} on {card} — {why}")
        return 0
    for effect, ref, path, line, card in unexpected:
        print(f"NEW: {effect} <- {ref} on {card} ({path}:{line})", file=sys.stderr)
    for effect, card in stale:
        print(f"STALE: allowlist keeps {effect} on {card}, site is gone", file=sys.stderr)
    return 1 if unexpected or stale else 0


if __name__ == "__main__":
    sys.exit(main())
