#!/usr/bin/env python3
"""One printed line, two encodings: cards that share an ability word for word and don't share its definition.

Usage:
    target/debug/dump_cards --grep "" > all.tsv
    python3 scripts/same_line.py all.tsv ORACLE_CARDS.jsonl.gz [--min 2] [--names "A|B"]

The oracle file is Scryfall's "oracle cards" (`preview_gaps.py` downloads the same one). A line's encoding is the piece of
a definition (a trigger, an ability, a static, the spell's effect ..) most cards printing it have; a card without it is a
row, with its own nearest piece and what differs. Most rows are two ways to say one thing: read them for the odd word.
The inverse of `audit_same_encoding.py`.
"""
import argparse
import collections
import difflib
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from phrasebook import fronts  # noqa: E402

TOKEN = re.compile(r'"(?:[^"\\]|\\.)*"|[{}\[\](),:]|[^\s{}\[\](),:"]+')
SKIP = {"name", "cost", "card_types", "supertypes", "subtypes", "power", "toughness", "base_loyalty", "color_identity", "keywords"}
WORDS = {"description", "prompt", "label", "reason"}


def parse(text):
    """Rust's `{:?}` as (head, [(key, value)]) nodes, strings under `WORDS` blanked."""
    toks, at = TOKEN.findall(text), 0

    def value():
        nonlocal at
        head = []
        while at < len(toks) and toks[at] not in "{}[](),:":
            head.append(toks[at])
            at += 1
        head = " ".join(head)
        if at < len(toks) and toks[at] in "{[(":
            shut = {"{": "}", "[": "]", "(": ")"}[toks[at]]
            head += toks[at]
            at += 1
            kids = []
            while at < len(toks) and toks[at] != shut:
                kid, key = value(), None
                if at < len(toks) and toks[at] == ":":
                    at += 1
                    key, kid = kid[0], value()
                kids.append((key, ("_", []) if key in WORDS else kid))
                if at < len(toks) and toks[at] == ",":
                    at += 1
            at += 1
            return head, kids
        return head, []

    return value()


DULL = {"None", "false", "[", "0", "Noop", '""', "{", "ManaCost{"}


def show(node):
    head, kids = node
    inner = []
    for key, kid in kids:
        s = show(kid)
        if key and (s in ("None", "false", "[]", "0", "Noop", '""', "{}", "_", "ManaCost{symbols: []}") or key in WORDS):
            continue
        inner.append(f"{key}: {s}" if key else s)
    return head + ", ".join(inner) + {"{": "}", "[": "]", "(": ")"}.get(head[-1:], "")


def pieces(node):
    out = []
    for key, kid in node[1]:
        if key in SKIP:
            continue
        if kid[0] == "[":
            out += [f"{key}: {show(k)}" for _, k in kid[1]]
        else:
            s = show(kid)
            if s not in ("None", "false", "[]", "0", "Noop", '""', "{}", "ManaCost{symbols: []}"):
                out.append(f"{key}: {s}")
    return out


def differ(a, b):
    a, b = TOKEN.findall(a), TOKEN.findall(b)
    out = []
    for op, i, j, k, m in difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes():
        if op != "equal":
            out.append(f"-{' '.join(a[i:j])[:160]}- +{' '.join(b[k:m])[:160]}+")
    return " ; ".join(out)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("dump")
    ap.add_argument("oracle")
    ap.add_argument("--min", type=int, default=2)
    ap.add_argument("--near", type=float, default=0.75, help="how alike a row's two pieces are at least")
    ap.add_argument("--names", default="")
    args = ap.parse_args()
    defs = {}
    for row in open(args.dump, encoding="utf-8"):
        cells = row.rstrip("\n").split("\t")
        body = next((c for c in cells if c.startswith("CardDefinition")), None)
        if body:
            node = parse(body)
            name = dict((k, v) for k, v in node[1])["name"][0].strip('"')
            defs.setdefault(name, pieces(node))
    lines, texts = collections.defaultdict(list), {}
    for name, _, text in fronts(args.oracle):
        if name in defs:
            own = [ln.strip() for ln in text.split("\n") if len(ln.strip()) > 24]
            texts[name] = own
            for ln in set(own):
                lines[ln].append(name)
    only = set(filter(None, args.names.split("|")))
    rows = far = 0
    for line, names in sorted(lines.items(), key=lambda kv: (-len(kv[1]), kv[0])):
        if len(names) < args.min:
            continue
        tally = collections.Counter(p for n in names for p in set(defs[n]))
        # A piece other lines of the same cards explain is no encoding of this one.
        best = [(k, p) for p, k in tally.items() if k > 1 or len(names) == 2]
        whole, k = None, 0
        for c, p in best:
            if c > k:
                whole, k = p, c
        if k == len(names):
            continue
        if k < 2:
            a, b = names[0], names[1]
            pairs = [(difflib.SequenceMatcher(None, x, y, autojunk=False).quick_ratio(), x, y) for x in defs[a] for y in defs[b]]
            if len(names) != 2 or not pairs:
                far += 1
                continue
            _, x, y = max(pairs)
            if x.split(": ", 1)[1] in y or y.split(": ", 1)[1] in x or difflib.SequenceMatcher(None, x, y, autojunk=False).ratio() < args.near:
                far += 1
                continue
            print(f"## [2] {line}\n   {a} | {b}: {differ(x, y)}")
            rows += 1
            continue
        out = []
        core = whole.split(": ", 1)[1]
        for n in names:
            if any(core in p for p in defs[n]) or (only and n not in only):
                continue
            near = max(defs[n], key=lambda p: difflib.SequenceMatcher(None, whole, p, autojunk=False).quick_ratio(), default="nothing")
            if 2 * k < len(names) or difflib.SequenceMatcher(None, whole, near, autojunk=False).ratio() < args.near:
                far += 1
                continue
            out.append(f"   {n}: {differ(whole, near)}")
        if out:
            print(f"## [{k}/{len(names)}] {line}")
            print("\n".join(out[:12]))
            rows += len(out)
    print(f"{rows} rows, {far} with nothing near", file=sys.stderr)


if __name__ == "__main__":
    main()
