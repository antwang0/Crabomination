#!/usr/bin/env python3
"""Cards Scryfall knows and the catalog doesn't, newest set first: what a preview season added.

Usage:
    python3 scripts/preview_gaps.py [FILE.jsonl.gz] [--all]

Downloads Scryfall's "oracle cards" (26 MB) unless FILE is one. Un-set, playtest and promo-only cards are left out
without `--all` (docs/CARD_BACKLOG "Playtest and un-set cards"). Each row: set, release date, name, type line, text.
"""
import gzip
import json
import re
import sys
import tempfile
import unicodedata
import urllib.request
from pathlib import Path

CATALOG = Path(__file__).resolve().parent.parent / "crabomination_catalog" / "src"
NOT_CARDS = {"token", "double_faced_token", "emblem", "art_series", "vanguard", "scheme", "planar"}
SIDESHOWS = {"funny", "memorabilia", "token", "minigame", "promo"}


def get(url):
    head = {"User-Agent": "preview-gaps/1.0", "Accept": "*/*"}
    return urllib.request.urlopen(urllib.request.Request(url, headers=head)).read()


def plain(name):
    # A catalog literal may spell an accent `\u{ee}`.
    name = re.sub(r"\\u\{([0-9a-fA-F]+)\}", lambda m: chr(int(m[1], 16)), name)
    return unicodedata.normalize("NFKD", name).encode("ascii", "ignore").decode().replace('"', "")


def main():
    files = [a for a in sys.argv[1:] if not a.startswith("--")]
    if files:
        path = files[0]
    else:
        bulk = json.loads(get("https://api.scryfall.com/bulk-data"))["data"]
        row = next(d for d in bulk if d["type"] == "oracle_cards")
        path = tempfile.NamedTemporaryFile(suffix=".jsonl.gz", delete=False).name
        Path(path).write_bytes(get(row["jsonl_download_uri"]))
    known = set()
    for src in CATALOG.rglob("*.rs"):
        # Line by line: a literal that runs over a line would shift every pair after it.
        for line in src.read_text(encoding="utf-8").split("\n"):
            for lit in re.findall(r'"((?:[^"\\]|\\.){2,80})"', line):
                known.add(plain(lit.replace('\\"', '"')))
    rows = []
    for line in gzip.open(path, "rt", encoding="utf-8"):
        c = json.loads(line)
        front = plain(c["name"].split(" // ")[0])
        if c["layout"] in NOT_CARDS or {front, plain(c["name"])} & known:
            continue
        if "--all" not in sys.argv and (c["set_type"] in SIDESHOWS or c.get("security_stamp") == "acorn"):
            continue
        for face in c.get("card_faces") or [c]:
            text = " / ".join((face.get("oracle_text") or "").split("\n"))
            rows.append((c["released_at"], c["set"], f'{face["name"]} {face.get("mana_cost", "")} | {face.get("type_line", "")} | {text}'))
    for released, code, text in sorted(rows, reverse=True):
        print(f"{released} {code:5} {text}")
    print(f"{len(rows)} faces missing", file=sys.stderr)


if __name__ == "__main__":
    main()
