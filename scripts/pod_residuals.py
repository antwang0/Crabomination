#!/usr/bin/env python3
"""Per-deck residuals of the Commander pod decks, read off the card docs.

For every `PodDeck` in `crabomination/src/pod/seats.rs::target_decks`, resolve
its `*_COMMANDERS` / `*_MAIN` factory lists (`pod/decks.rs`) to the catalog
factory and read that factory's `///` doc comment. A card whose doc names a
gap — "Residual", "Approximation", "approximated", "not modelled", "is the
engine's pick", a "may" that "collapses" / is "always taken", a target
"picked at resolution rather than targeted", "modeled as", "stands in for",
"simplified to" — counts against its deck; a bare "⚠" marks history, not a
gap. The doc is the source the trackers summarise, so this keeps
DECK_FEATURES' deck table honest; read the flagged doc before believing it
(`audit_incomplete` found docs ~30% stale). A card with an open 🟡 row in
INCOMPLETE_CARDS.md counts too, whatever its doc says (the two drift apart).

  scripts/pod_residuals.py             # per-deck counts, complete decks too
  scripts/pod_residuals.py --cards     # every flagged card with its doc line
  scripts/pod_residuals.py --summary   # one line: decks complete / partial
  scripts/pod_residuals.py --table     # the markdown table DECK_FEATURES carries
  scripts/pod_residuals.py --rank [N]  # cards by decks they are the sole residual of
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MARKERS = re.compile(
    r"residual|approximat|not modell?ed|engine's pick|engine picks|isn't modell?ed|is dropped|are dropped|is omitted|are omitted|collapses|always taken|rather than targeted"
    r"|modell?ed as|stands? in for|simplification|simplified to",
    re.I,
)


def factory_docs():
    """fn name -> doc comment text, over the whole catalog."""
    docs = {}
    for f in (ROOT / "crabomination_catalog" / "src").rglob("*.rs"):
        lines = f.read_text(encoding="utf-8").splitlines()
        for i, line in enumerate(lines):
            m = re.match(r"\s*pub fn ([a-z0-9_]+)\(\) -> CardDefinition", line)
            if not m:
                continue
            j = i - 1
            doc = []
            while j >= 0 and (lines[j].strip().startswith("///") or lines[j].strip().startswith("#[")):
                if lines[j].strip().startswith("///"):
                    doc.append(lines[j].strip()[3:].strip())
                j -= 1
            docs.setdefault(m.group(1), " ".join(reversed(doc)))
    return docs


def incomplete_factories():
    """Factory names of the cards INCOMPLETE_CARDS.md lists as open (🟡)."""
    out = set()
    for line in (ROOT / "INCOMPLETE_CARDS.md").read_text(encoding="utf-8").splitlines():
        m = re.match(r"\|\s*🟡\s*([^|]+?)\s*\|", line)
        if m:
            name = re.sub(r"[’'\"]", "", m.group(1).split(" // ")[0]).lower()
            out.add(re.sub(r"[^a-z0-9]+", "_", name).strip("_"))
    return out


def deck_lists():
    src = (ROOT / "crabomination" / "src" / "pod" / "decks.rs").read_text(encoding="utf-8")
    consts = {}
    for m in re.finditer(r"pub const ([A-Z0-9_]+): &\[CardFactory\] =\s*&\[(.*?)\];", src, re.S):
        body = re.sub(r"//[^\n]*", "", m.group(2))
        consts[m.group(1)] = [t.strip() for t in body.split(",") if t.strip()]
    mod = (ROOT / "crabomination" / "src" / "pod" / "seats.rs").read_text(encoding="utf-8")
    body = mod[mod.index("pub fn target_decks"):]
    decks = []
    for m in re.finditer(
        r'PodDeck\s*\{\s*name:\s*"((?:[^"\\]|\\.)+)",\s*commanders:\s*decks::([A-Z0-9_]+),\s*main:\s*decks::([A-Z0-9_]+)',
        body,
    ):
        decks.append((m.group(1).replace('\\"', '"'), consts.get(m.group(2), []) + consts.get(m.group(3), [])))
    return decks


def rank(docs, open_rows, decks, n):
    """Cards ranked by how many decks they alone keep from clean (plus half a
    point per deck they share with one other residual)."""
    import collections
    sole, two, anyd = collections.Counter(), collections.Counter(), collections.Counter()
    for _, cards in decks:
        flagged = sorted({c for c in cards if MARKERS.search(docs.get(c, "")) or c in open_rows})
        for c in flagged:
            anyd[c] += 1
        if len(flagged) == 1:
            sole[flagged[0]] += 1
        if len(flagged) == 2:
            for c in flagged:
                two[c] += 0.5
    score = {c: sole[c] + two[c] for c in anyd}
    for c, s in sorted(score.items(), key=lambda kv: -kv[1])[:n]:
        where = "🟡 row" if c in open_rows else "doc"
        print(f"{s:5.1f} sole={sole[c]:3} any={anyd[c]:4} {c} ({where})")


def main():
    docs = factory_docs()
    open_rows = incomplete_factories()
    decks = deck_lists()
    if "--rank" in sys.argv:
        i = sys.argv.index("--rank")
        n = int(sys.argv[i + 1]) if len(sys.argv) > i + 1 and sys.argv[i + 1].isdigit() else 40
        rank(docs, open_rows, decks, n)
        return
    show_cards = "--cards" in sys.argv
    table = "--table" in sys.argv
    if table:
        print("| # | Deck | Cards with a residual |")
        print("|---|---|---|")
    complete = 0
    for i, (name, cards) in enumerate(decks, 1):
        flagged = sorted({c for c in cards if MARKERS.search(docs.get(c, "")) or c in open_rows})
        complete += not flagged
        if table:
            if flagged:
                print(f"| {i} | {name} | {len(flagged)}: {', '.join(flagged)} |")
            continue
        if "--summary" in sys.argv:
            continue
        print(f"{i:3} {name}: {len(cards)} cards, {len(flagged)} with residuals")
        if show_cards:
            for c in flagged:
                hit = MARKERS.search(docs.get(c, ""))
                if hit is None:
                    print(f"      {c}: (open 🟡 row in INCOMPLETE_CARDS.md)")
                    continue
                lo = max(0, hit.start() - 60)
                print(f"      {c}: …{docs[c][lo:hit.end() + 100]}…")
    tail = f"{complete} / {len(decks)} pod decks carry no residual in their card docs or INCOMPLETE_CARDS"
    print(f"\n{tail}; the rest are listed." if table else tail)


if __name__ == "__main__":
    main()
