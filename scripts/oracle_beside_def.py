#!/usr/bin/env python3
"""Printed text beside a compact dump of each card's definition, for reading.

    target/debug/dump_cards --grep "" > all.tsv
    scripts/oracle_beside_def.py all.tsv [--min-text 70] [--names names.txt] [--parts 12 --out DIR]

Two lines a card: `# Name | oracle` (reminder text gone), then the definition
with every default field dropped. Reading ~6,900 unseated cards this way found
~160 wrong ones that no regex census had; a seated sample ran at ~1 %
(two-hundred-nineteenth). `*` marks a card frozen in a duel pool: its fix is a
`commander_texts.rs` row.
"""
import argparse
import json
import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parent.parent
POOLS = ["cube.rs", "sos_mode.rs", "demo.rs", "fra_mode.rs"]
EMPTY = re.compile(
    r'\b\w+: (?:None|false|\[\]|0|Noop|""|\{\}|Fixed\(0\)|ManaCost \{ symbols: \[\] \})(?:, |(?= \}))'
)
HOLLOW = re.compile(r"\b\w+: \w+ \{ *\}(?:, |(?= \}))")


def compact(d):
    prev = None
    while prev != d:
        prev = d
        d = HOLLOW.sub("", EMPTY.sub("", d))
    d = re.sub(r"Const\((-?\d+)\)", r"\1", d)
    d = re.sub(r"ManaCost \{ symbols: \[(.*?)\] \}", r"<\1>", d)
    d = re.sub(r"(?:Colored|Generic)\((\w+)\)", r"\1", d)
    for long, short in [("SelectionRequirement", "R"), ("TriggeredAbility", "Trig"), ("EventSpec", "Ev"),
                        ("ActivatedAbility", "Act"), ("StaticAbility", "Stat")]:
        d = d.replace(long, short)
    return re.sub(r'^CardDefinition \{ name: "[^"]*", (?:cost: <[^>]*>, )?', "", d)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("dump")
    ap.add_argument("--min-text", type=int, default=0, help="skip cards whose oracle is shorter")
    ap.add_argument("--names", help="only the cards named in this file")
    ap.add_argument("--parts", type=int, default=1)
    ap.add_argument("--out", help="write part files here instead of stdout")
    args = ap.parse_args()

    oracle = json.loads((ROOT / "scripts/.scryfall_cache.json").read_text())
    frozen = set()
    for f in POOLS:
        frozen |= set(re.findall(r"\b[a-z][a-z0-9_]{3,}\b", (ROOT / "crabomination/src" / f).read_text()))
    want = {l.strip() for l in open(args.names)} if args.names else None

    rows = []
    for line in open(args.dump, errors="replace"):
        name, _, d = line.partition("\t")
        card = oracle.get(name)
        if not isinstance(card, dict) or (want is not None and name not in want):
            continue
        faces = [f for f in card.get("card_faces") or [card] if isinstance(f, dict)]
        text = " // ".join(
            f"{f.get('mana_cost') or ''} {f.get('type_line') or ''} {f.get('power') or ''}/{f.get('toughness') or ''} :: "
            + re.sub(r"\([^)]*\)", "", f.get("oracle_text") or "").replace("\n", " / ")
            for f in faces)
        if len(text) < args.min_text:
            continue
        ident = re.sub(r"[^a-z0-9]+", "_", re.sub(r"['’,]", "", name.lower())).strip("_")
        mark = "* " if ident in frozen or ident.split("__")[0] in frozen else ""
        rows.append(f"# {mark}{name} | {text}\n  {compact(d.strip())}\n")

    if not args.out:
        print("".join(rows), end="")
        return
    out = pathlib.Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    for i in range(args.parts):
        (out / f"part_{i:03}.txt").write_text("".join(rows[i::args.parts]))
    print(f"{len(rows)} cards in {args.parts} part(s)")


if __name__ == "__main__":
    main()
