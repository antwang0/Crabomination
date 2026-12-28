#!/usr/bin/env python3
"""Every card that prints a phrase, held against the others that print it (CR 109.2, 601.2c, 603.2, 613.1).

Usage:
    cargo build -p crabomination --example phrasebook
    target/debug/examples/phrasebook targets > /tmp/t.tsv      # a minute; or hears, lords, eludes
    python3 scripts/phrasebook.py targets /tmp/t.tsv [ORACLE_CARDS.jsonl.gz]

The oracle file is Scryfall's "oracle cards" (`preview_gaps.py` downloads the same one); without it, it is fetched.
A row: [phrase] how many agree / how many print it | what this card reaches besides | what it misses | the cards.
A row is a lead: a card with another first target, a level, or a zone of its own differs rightly. `hears` in a debug
engine is slow; build it with `--config profile.dev.package.crabomination.opt-level=1` in a target dir of its own.
"""
import collections
import gzip
import json
import re
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from preview_gaps import NOT_CARDS, get  # noqa: E402

STOP = (r"(?= (gets?|gains?|deals?|has|have|loses?|becomes?|to|until|and|can.t|unless|where|under|into|onto|that isn|then|each|draws?"
        r"|discards?|sacrifices?|reveals?|exiles?|mills?|puts?|may|is|was|for|as|at|perpetually|equal|face|on|if|instead|this turn"
        r"|this way|phases|doesn|fights?|explores?|deal|connives?|twice|shuffles?|creates?|chooses?|searches|blocks|enters|during"
        r"|among|it|up|except|unattached|he|she|they|gain|get|attacks?|pays?|divided|by)\b|[.,;:]|$)")
TARGET = re.compile(r"\b((?:(?:up to \w+|any number of|one or two|two|three|four|x|other|another|any) )*targets?\b(?: .*?)?)" + STOP, re.I)
LIST = re.compile(r"((?:\w+(?: \w+)?, )+)((?:and/or|or|and) )")


def fronts(path):
    """(name, type line, text without reminders, the card's own name as `~`), once a name."""
    seen = set()
    for line in gzip.open(path, "rt", encoding="utf-8"):
        c = json.loads(line)
        face = (c.get("card_faces") or [c])[0]
        name = face["name"]
        if c["layout"] in NOT_CARDS or name in seen:
            continue
        seen.add(name)
        text = re.sub(r"\([^)]*\)", "", face.get("oracle_text") or "")
        for own in sorted({name, name.split(",")[0], name.split(" of ")[0]}, key=len, reverse=True):
            if len(own) > 3:
                text = text.replace(own, "~")
        text = re.sub(r"\b[Tt]his (creature|artifact|enchantment|land|Equipment|Aura|Vehicle|Saga|token|permanent|Siege|Spacecraft)\b", "~", text)
        yield name, face.get("type_line", ""), text


def named(line):
    """The noun of each "target ..", in order."""
    line = LIST.sub(lambda m: m[1].replace(", ", "/ ") + m[2], line)
    out = []
    for m in TARGET.finditer(line):
        noun = re.sub(r"^(?:(?:up to \w+|any number of|one or two|two|three|four|x) )+", "", m[1].lower())
        out.append(re.sub(r"^targets? ", "", noun.replace("targets", "target")))
    return out


def by_kind(kind_line, text):
    """The text's lines by the kind of ability each is: spell, activated, triggered, loyalty."""
    spell = not re.search(r"Creature|Artifact|Enchantment|Planeswalker|Land|Battle", kind_line)
    kinds, last = {"s": [], "a": [], "t": [], "l": []}, None
    for line in text.split("\n"):
        if re.match(r"([+\u2212-]?(\d+|X)|0): ", line):
            last = kinds["l"]
            last.append(line.split(":", 1)[1])
        elif line.startswith("\u2022"):
            if last:
                last[-1] += " " + line
            else:
                kinds["s"].append(line)
        elif re.match(r"^([A-Z][\w'\u2019 ,-]* \u2014 )?(When|Whenever|At) ", line):
            last = kinds["t"]
            last.append(line)
        elif not spell and re.match(r'^[^"]*?: ', line):
            last = kinds["a"]
            last.append(line.split(": ", 1)[1])
        elif spell:
            last = kinds["s"]
            last.append(line)
    return kinds


def targets(rows, fronts):
    groups = collections.defaultdict(lambda: collections.defaultdict(list))
    for name, kind_line, text in fronts:
        if name not in rows:
            continue
        got = collections.defaultdict(lambda: collections.defaultdict(dict))
        for kind, i, slot, what in rows[name]:
            mode, slot = slot.split(".")
            # Itself aside: a spell and a land have none to offer.
            got[kind][int(i), int(mode)][int(slot)] = ",".join(w for w in what.split(",") if "ITSELF" not in w)
        for kind, lines in by_kind(kind_line, text).items():
            units = [named(part) for line in lines for part in (line.split("\u2022") if "\u2022" in line else [line])]
            units = [u for u in units if u]
            mine = [[slots[s] for s in sorted(slots)] for _, slots in sorted(got[kind].items())]
            if len(units) != len(mine):
                continue
            for i, (nouns, slots) in enumerate(zip(units, mine)):
                groups[nouns[0]][slots[0]].append(f"{name}/{kind}{i}")
                if len(nouns) == len(slots):
                    for noun, slot in list(zip(nouns, slots))[1:]:
                        groups["2nd " + noun][slot].append(f"{name}/{kind}{i}")
    return groups


def hears(rows, fronts):
    groups = collections.defaultdict(lambda: collections.defaultdict(list))
    for name, _, text in fronts:
        if name not in rows:
            continue
        events = []
        for line in re.sub(r'"[^"]*"', "QUOTE", text).split("\n"):
            line = re.sub(r"^[A-Z][\w'\u2019 ,!-]*? \u2014 ", "", line)
            m = re.match(r"(?:When|Whenever|At) [^,]*(?:, if [^,]*)?(?:, (?:or|and/or) [^,]*)?", line)
            if m:
                events.append(m[0].lower())
        mine = sorted((int(i), what) for _, i, _, what in rows[name])
        if len(events) == len(mine):
            for event, (i, what) in zip(events, mine):
                groups[event][what].append(f"{name}/{i}")
    return groups


def lords(rows, fronts):
    groups = collections.defaultdict(lambda: collections.defaultdict(list))
    for name, _, text in fronts:
        who = set()
        for line in re.sub(r'"[^"]*"', "QUOTE", text).split("\n"):
            if re.match(r"(When|Whenever|At|\{|[+\d\u2212]) ?", line) or ": " in line:
                continue
            for part in re.split(r"(?<=\.) ", line):
                m = re.match(r"(.*?)(,? and )?\b(?:gets?|has|have|gain|can.t (?:block|attack))\b", part)
                if m and len(m[1]) > 2 and "until end of turn" not in part:
                    who.add(m[1].strip().lower())
        if len(who) == 1 and name in rows:
            what = sorted({w for *_, row in rows[name] for w in row.split(",")})
            groups[who.pop()][",".join(what)].append(name)
    return groups


def eludes(rows, fronts):
    alone = ["flying", "menace", "fear", "intimidate", "skulk", "shadow", "horsemanship"]
    groups = collections.defaultdict(lambda: collections.defaultdict(list))
    for name, _, text in fronts:
        if name not in rows:
            continue
        says = {w.strip() for line in text.split("\n") for w in re.split(r"[,;] ", line.lower().rstrip("."))}
        says = {w for w in says if w in alone or w.startswith("protection from") or w.endswith("walk")}
        for part in re.split(r"(?<=\.) |\n", text):
            if re.search(r"can.t be blocked|blocked only", part) and not re.match(r"(When|Whenever|At|\{)", part) and ": " not in part:
                says.add(part.lower())
        groups[" & ".join(sorted(says))][rows[name][0][3]].append(name)
    return groups


def main():
    mode, tsv = sys.argv[1:3]
    if len(sys.argv) > 3:
        oracle = sys.argv[3]
    else:
        bulk = json.loads(get("https://api.scryfall.com/bulk-data"))["data"]
        row = next(d for d in bulk if d["type"] == "oracle_cards")
        oracle = tempfile.NamedTemporaryFile(suffix=".jsonl.gz", delete=False).name
        Path(oracle).write_bytes(get(row["jsonl_download_uri"]))
    rows = collections.defaultdict(list)
    for line in open(tsv, encoding="utf-8"):
        cells = line.rstrip("\n").split("\t")
        if len(cells) == 5:
            rows[cells[0]].append(cells[1:])
    groups = {"targets": targets, "hears": hears, "lords": lords, "eludes": eludes}[mode](rows, fronts(oracle))

    def few(words):
        # `+`: said again on the board where seat 0 attacks.
        words = [w for w in words if not w.startswith("+")] or words
        return " ".join(w.replace(" ", "_") for w in words[:14]) + (f" ..{len(words)}" if len(words) > 14 else "")

    print(f"{len(groups)} phrases", file=sys.stderr)
    for phrase, ways in sorted(groups.items()):
        most = max(ways, key=lambda w: len(ways[w]))
        usual, total = set(most.split(",")), sum(map(len, ways.values()))
        for way, names in ways.items():
            if way == most:
                continue
            here = set(way.split(","))
            more = f" ..{len(names)}" if len(names) > 4 else ""
            print(f"[{phrase}] {len(ways[most])}/{total} | EXTRA {few(sorted(here - usual))} | MISS {few(sorted(usual - here))}"
                  f" | {'; '.join(names[:4])}{more}")


if __name__ == "__main__":
    main()
