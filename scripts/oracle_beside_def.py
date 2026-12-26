#!/usr/bin/env python3
"""Printed text beside a compact dump of each card's definition, for reading.

    target/debug/dump_cards --grep "" > all.tsv
    scripts/oracle_beside_def.py all.tsv [--min-text 70] [--names names.txt] [--parts 12 --out DIR]
    scripts/oracle_beside_def.py all.tsv --seated [--max-seats 3] --slim --min-text 250 --parts 6 --out DIR

Two lines a card: `# Name | oracle` (reminder text gone), then the definition
with every default field dropped. Reading ~6,900 unseated cards this way found
~160 wrong ones that no regex census had; a seated sample ran at ~1 %
(two-hundred-nineteenth). `*` marks a card frozen in a duel pool: its fix is a
`commander_texts.rs` row. `--seated` keeps the unfrozen cards of the pod decks,
most seated first, `--unseated` the unfrozen rest by rulings length; `--rulings DIR` adds a line of each card's own rulings (DIR
holds Scryfall's bulk `oracle.jsonl.gz` and `rulings.jsonl.gz`; one printed on
more than `--shared` cards is the mechanic's, and left out) and keeps only the
cards that have one; `--slim` drops what other gates check (type line, colours,
descriptions): 650 cards are ~130k tokens (two-hundred-twenty-first).
"""
import argparse
import collections
import gzip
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


SLIM = [
    (r"sac_other_mv: Any, *", ""), (r", zone: Printed\b", ""), (r"supertypes: \[[^\]]*\], ", ""),
    (r"^card_types: \[[^\]]*\], ", ""), (r"creature_types: \[[^\]]*\],? *", ""), (r"subtypes: Subtypes \{ *\}, ", ""),
    (r'description: "(?:[^"\\]|\\.)*", ', ""), (r"event: Ev \{ kind: (.*?), scope: (\w+),? *\}", r"on \1/\2"),
    ("activated_abilities", "ACT"), ("triggered_abilities", "TRIG"), ("static_abilities", "STAT"),
    ("TargetFiltered", "TF"), ("ControlledByYou", "CBY"),
]


def own_rulings(folder, shared):
    """name -> its rulings, without those `shared` cards or more have word for word."""
    folder = pathlib.Path(folder)
    ids = {}
    with gzip.open(folder / "oracle.jsonl.gz", "rt") as f:
        for line in f:
            card = json.loads(line)
            if card.get("oracle_id") and "token" not in card.get("layout", ""):
                ids[card["oracle_id"]] = card["name"]
    texts, seen = collections.defaultdict(list), collections.Counter()
    with gzip.open(folder / "rulings.jsonl.gz", "rt") as f:
        for line in f:
            r = json.loads(line)
            if r["oracle_id"] in ids:
                texts[ids[r["oracle_id"]]].append(r["comment"])
                seen[re.sub(re.escape(ids[r["oracle_id"]].split(",")[0]), "~", r["comment"])] += 1
    out = {}
    for name, rs in texts.items():
        kept = [r for r in rs if seen[re.sub(re.escape(name.split(",")[0]), "~", r)] < shared]
        if kept:
            out[name] = kept
    return out


def slim(d):
    for a, b in SLIM:
        d = re.sub(a, b, d)
    return d


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("dump")
    ap.add_argument("--min-text", type=int, default=0, help="skip cards whose oracle is shorter")
    ap.add_argument("--names", help="only the cards named in this file")
    ap.add_argument("--parts", type=int, default=1)
    ap.add_argument("--out", help="write part files here instead of stdout")
    ap.add_argument("--slim", action="store_true", help="drop the fields other gates check")
    ap.add_argument("--seated", action="store_true", help="unfrozen pod-deck cards only, most seated first")
    ap.add_argument("--unseated", action="store_true", help="unfrozen cards no pod deck holds, longest rulings first")
    ap.add_argument("--rulings", metavar="DIR", help="add each card's own rulings; skip a card without")
    ap.add_argument("--shared", type=int, default=4, help="a ruling on this many cards is not a card's own")
    ap.add_argument("--max-seats", type=int, help="with --seated: at most this many seats")
    args = ap.parse_args()

    oracle = json.loads((ROOT / "scripts/.scryfall_cache.json").read_text())
    frozen = set()
    for f in POOLS:
        frozen |= set(re.findall(r"\b[a-z][a-z0-9_]{3,}\b", (ROOT / "crabomination/src" / f).read_text()))
    seats = collections.Counter(
        re.findall(r"\b[a-z][a-z0-9_]{2,}\b", (ROOT / "crabomination/src/pod/decks.rs").read_text())
    ) if args.seated or args.unseated else {}
    want = {l.strip() for l in open(args.names)} if args.names else None

    rulings = own_rulings(args.rulings, args.shared) if args.rulings else None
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
        n = seats.get(ident, 0) or seats.get(ident.split("__")[0], 0)
        if args.seated and (mark or not n or n > (args.max_seats or n)):
            continue
        if args.unseated and (mark or n):
            continue
        if rulings is not None and name not in rulings:
            continue
        said = "  ruling: " + " | ".join(rulings[name]) + "\n" if rulings else ""
        body = compact(d.strip())
        if args.unseated:
            n = len(said)
        rows.append((n, f"# {mark}{name} | {text}\n{said}  {slim(body) if args.slim else body}\n"))
    if args.seated or args.unseated:
        rows.sort(key=lambda r: -r[0])
    rows = [r for _, r in rows]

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
