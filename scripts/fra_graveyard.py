"""Summarise CRAB_GY_AUDIT rows for deck A only. One gauntlet list per directory."""
import argparse
from collections import Counter, defaultdict
import csv
import json
from pathlib import Path


def turns(path):
    # Filename is seed_pair_aSeat0_counter. The gauntlet swaps seats each game.
    seat = 1 - int(path.stem.split("_")[-2])
    by_turn = defaultdict(list)
    with path.open() as f:
        for i, line in enumerate(f, 1):
            if line.startswith("# gy "):
                action = json.loads(line[5:])
                if action["seat"] == seat:
                    action["line"] = i
                    by_turn[action["turn"]].append(action)
    return by_turn


def options(row):
    return set(row["casts"] + row["activations"])


def summarise(folder, out):
    games = sorted(folder.glob("*.txt"))
    if not games:
        raise ValueError(f"No traces in {folder}")
    counts = defaultdict(Counter)
    with out.open("w") as f:
        writer = csv.writer(f, delimiter="\t", lineterminator="\n")
        writer.writerow(["game", "turn", "card", "used", "competing", "passed_postcombat", "target", "line"])
        for game in games:
            for turn, rows in turns(game).items():
                for name in sorted(set.union(*(options(r) for r in rows))):
                    seen = [r for r in rows if name in options(r)]
                    chosen = [r for r in seen if r["chosen"] == name]
                    competing = any(len(options(r)) > 1 for r in seen)
                    passes = [r for r in seen if r["pass"] and r["post"]]
                    # A review candidate only. Leaving mana up can be correct.
                    passed = bool(passes and not chosen)
                    counts[name].update(turns=1, used=int(bool(chosen)), competing=int(competing),
                                        passed=int(passed))
                    sample = (chosen or passes or seen)[-1]
                    writer.writerow([game.name, turn, name, int(bool(chosen)), int(competing),
                                     int(passed), sample["target"] or "", sample["line"]])
    print(folder.name, len(games), "games")
    if not counts:
        print("No opportunities recorded. Check CRAB_GY_AUDIT and the deck.")
    for name, stats in sorted(counts.items()):
        print(name, dict(stats))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    summarise(args.folder, args.out)
