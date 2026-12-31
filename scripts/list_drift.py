#!/usr/bin/env python3
"""Cards the catalog lists as playtest (`PLAYTEST`) or Arena-only (`ALCHEMY`) that have been printed for play since.

    python3 scripts/list_drift.py [DEFAULT_CARDS.jsonl.gz]

Such a card is legal in no format here (`all_factories::is_playtest`, `is_digital_only`). Downloads Scryfall's "default cards"
(56 MB) unless FILE is one. A row: list, name, the set that printed it, its date.
"""
import gzip
import json
import re
import sys
import tempfile
from pathlib import Path

from preview_gaps import get, plain

SETS = Path(__file__).resolve().parent.parent / "crabomination_catalog" / "src" / "sets"
FOR_PLAY = {"core", "expansion", "masters", "commander", "draft_innovation", "starter", "eternal", "masterpiece", "duel_deck"}


def names_of(listed):
    """The printed name behind each factory of the list, read off its body."""
    factories = (SETS / "all_factories.rs").read_text(encoding="utf-8")
    body = re.search(rf"^static {listed}: &\[Factory\] = &\[(.*?)^\];", factories, re.M | re.S)[1]
    wanted = set(re.findall(r"::(\w+),", body))
    names = {}
    for src in SETS.rglob("*.rs"):
        for m in re.finditer(r"^pub fn (\w+)\(\) -> CardDefinition \{\n(.*?)^\}", src.read_text(encoding="utf-8"), re.M | re.S):
            if m[1] in wanted:
                slug = m[1].replace("_", "")
                for lit in re.findall(r'"((?:[^"\\]|\\.){2,80})"', m[2]):
                    if re.sub(r"[^a-z0-9]", "", plain(lit).lower()) == slug:
                        names[plain(lit)] = m[1]
    return names


def main():
    if len(sys.argv) > 1:
        path = sys.argv[1]
    else:
        row = next(d for d in json.loads(get("https://api.scryfall.com/bulk-data"))["data"] if d["type"] == "default_cards")
        path = tempfile.NamedTemporaryFile(suffix=".jsonl.gz", delete=False).name
        Path(path).write_bytes(get(row["jsonl_download_uri"]))
    listed = {name: which for which in ("PLAYTEST", "ALCHEMY") for name in names_of(which)}
    seen = {}
    for line in gzip.open(path, "rt", encoding="utf-8"):
        c = json.loads(line)
        front = plain(c["name"].split(" // ")[0])
        which = listed.get(front)
        if not which or c.get("digital") or c["set_type"] not in FOR_PLAY or c.get("security_stamp") == "acorn" or c["border_color"] == "silver":
            continue
        if which == "PLAYTEST" and "playtest" in c.get("promo_types", []):
            continue
        seen.setdefault((which, front), (c["set"], c["released_at"], c["layout"]))
    for (which, name), where in sorted(seen.items()):
        if where[2] not in ("token", "double_faced_token", "art_series"):
            print(which, name, *where, sep="\t")
    print(f"{len(listed)} listed, {len(seen)} printed", file=sys.stderr)


if __name__ == "__main__":
    main()
