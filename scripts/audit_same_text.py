#!/usr/bin/env python3
"""Cards that print one sentence must be encoded one way (`audit_same_encoding.py` read backwards).

Each printed line is normalized (the card's name, numbers, colors, card and creature names out); the cards that share a
line share the identifiers their definitions name. A card that lacks one most of its group has, or has one nobody else
does and its other lines don't explain, is listed. A reading list, not a gate.

    target/debug/dump_cards --grep "" > all.tsv
    python3 scripts/audit_same_text.py all.tsv [--min 3] [--share 0.75]
"""
import argparse
import collections
import re

from audit_same_encoding import oracle

IDENT = re.compile(r"\b[A-Z][A-Za-z]+\b|\b[a-z_]+(?=: (?!None|false|\[\]|0\b|Noop|\"\"|\{\}))")
COLORS = r"\b(white|blue|black|red|green|plains|island|swamp|mountain|forest)\b"
NUMBERS = r"\b(\d+|one|two|three|four|five|six|seven|eight|nine|ten|x)\b"
# Prompts, names and tokens' own text say nothing about the encoding.
STRINGS = re.compile(r'"(?:[^"\\]|\\.)*"')


def lines(name, text):
    text = re.sub(r"\([^)]*\)", "", text)
    for n in sorted({name, name.split(",")[0], name.split(" // ")[0]}, key=len, reverse=True):
        text = text.replace(n, "~")
    for line in text.split("\n"):
        line = re.sub(r"^[A-Z][A-Za-z' ,!-]{2,40} — ", "", line.strip())
        line = re.sub(r"\bthis (creature|artifact|enchantment|land|permanent|aura|equipment|vehicle|spell|card)\b", "~", line, flags=re.I)
        # Another card's name, a creature type, a keyword of one card.
        line = re.sub(r"(?<!^)(?<![.:—] )\b[A-Z][a-z']+(?: (?:of |the |and )*[A-Z][a-z']+)*", "@", line)
        line = re.sub(r"\{[^}]*\}", "{}", line)
        line = re.sub(NUMBERS, "#", re.sub(COLORS, "%", line.lower()))
        if len(line) > 25:
            yield re.sub(r"\s+", " ", line).strip()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("tsv")
    ap.add_argument("--min", type=int, default=3)
    ap.add_argument("--share", type=float, default=0.75)
    a = ap.parse_args()
    text = oracle()
    idents, own = {}, {}
    for row in open(a.tsv, errors="replace"):
        cells = row.rstrip("\n").split("\t")
        name = next((c for c in cells[:4] if c in text), None)
        if name:
            idents[name] = set(IDENT.findall(STRINGS.sub("", " ".join(cells))))
            own[name] = set(lines(name, text[name]))
    groups = collections.defaultdict(list)
    for name, ls in own.items():
        for line in ls:
            groups[line].append(name)
    rows = []
    for line, names in groups.items():
        if len(names) < a.min:
            continue
        has = collections.Counter(i for n in names for i in idents[n])
        for ident, k in has.items():
            if k < len(names) and k / len(names) >= a.share and k >= 2:
                for n in names:
                    if ident not in idents[n]:
                        rows.append((k / len(names), len(names), n, ident, line))
    by = collections.defaultdict(list)
    for share, size, n, ident, line in rows:
        by[n, line].append((share, ident, size))
    for (n, line), got in sorted(by.items(), key=lambda r: (-max(g[0] for g in r[1]), r[0])):
        print(f"{n}\t{got[0][2]}\t{','.join(sorted(g[1] for g in got))}\t{line[:200]}")
    print(f"{len(by)} rows")


main()
