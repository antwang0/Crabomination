"""Check a matched FRA one-ply gauntlet and summarize search coverage."""
import argparse
import csv
import json
import re
from pathlib import Path

from fra_instant import trial

COLUMNS = "decisions multi actions evaluated limited missing_base failed would_change changed".split()
KINDS = ["priority", "stack", "attack", "block", "prompt"]


def parse(log, audit):
    rows = {}
    for kind, counts in re.findall(r"^one-ply (\w+) (\[.*\])$", log, re.M):
        row = dict(zip(COLUMNS, json.loads(counts), strict=True))
        if kind in rows or any(n < 0 for n in row.values()):
            raise ValueError(f"Invalid counters for {kind}")
        if not (row["changed"] <= row["would_change"] <= row["multi"] <= row["decisions"]
                and row["decisions"] + row["multi"] <= row["actions"]
                and row["evaluated"] <= row["actions"]
                and row["failed"] <= row["decisions"]):
            raise ValueError(f"Inconsistent counters for {kind}")
        if audit and row["changed"]:
            raise ValueError("Shadow pilot changed an action")
        rows[kind] = row
    if set(rows) != set(KINDS):
        raise ValueError("Incomplete one-ply coverage report")
    rows["all"] = {k: sum(r[k] for r in rows.values()) for k in COLUMNS}
    return rows


def game_counts(path):
    with path.open() as stream:
        reader = csv.reader(stream, delimiter="\t")
        columns = next(reader)
        if len(columns) != 11:
            raise ValueError("Expected five lists")
        games = decided = 0
        for row in reader:
            outcomes = list(map(int, row[1:]))
            if len(outcomes) != 10 or any(x < 0 for x in outcomes):
                raise ValueError("Malformed game counts")
            for i in range(0, len(outcomes), 2):
                total = outcomes[i] + outcomes[i+1]
                if total > 2:
                    raise ValueError("More than one pair per list")
                games += 2
                decided += total
        return games, decided


def summarize(folder, live_only=False):
    runs = ("trial",) if live_only else ("audit", "trial")
    if not live_only and (folder/"base.tsv").read_bytes() != (folder/"audit.tsv").read_bytes():
        raise ValueError("Shadow decisions changed gauntlet results")
    trial(folder)
    with (folder/"timings.tsv").open("w") as timing:
        write = csv.writer(timing, delimiter="\t").writerow
        write(["run", "games", "decided", "undecided", "seconds"])
        for run in ("base", *runs):
            games, decided = game_counts(folder/f"{run}.tsv")
            seconds = float((folder/f"{run}.seconds").read_text())
            write([run, games, decided, games-decided, seconds])
    with (folder/"coverage.tsv").open("w") as out:
        write = csv.writer(out, delimiter="\t").writerow
        write(["run", "window", *COLUMNS])
        for run in runs:
            rows = parse((folder/f"{run}.log").read_text(), run == "audit")
            for kind, row in rows.items():
                write([run, kind, *row.values()])
            print(run, rows["all"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--live-only", action="store_true", help="Independent field with no shadow audit")
    args = parser.parse_args()
    summarize(args.folder, args.live_only)
