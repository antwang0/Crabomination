"""Verify and score paired FRA graveyard branches against the original trace dump."""
import argparse
from collections import defaultdict
import csv
import json
import math
from pathlib import Path
import re
from statistics import mean

VALUE = {"W": 1, "D": .5, "L": 0}
PREFIX = "# branches "


def key(path):
    # The fourth field is a worker completion counter.
    return path.stem.rsplit("_", 1)[0]


def index(folder):
    result = {}
    for path in folder.glob("*.txt"):
        if key(path) in result:
            raise ValueError(f"Duplicate game in {folder}: {path}")
        result[key(path)] = path
    if not result:
        raise ValueError(f"No games in {folder}")
    return result


def verify(original, replay, theorix_max=None, *, land=False):
    """All prior moves, board snapshots, yard rows and end zones must match."""
    lines = original.read_text().splitlines()
    branch_lines = replay.read_text().splitlines()
    normal = [line for line in branch_lines if not line.startswith(PREFIX)]
    branches = [json.loads(line[len(PREFIX):]) for line in branch_lines if line.startswith(PREFIX)]
    # Dump footer counts all trace lines, including our appended diagnostics.
    for i, line in enumerate(normal):
        if line.startswith("= winner "):
            head, count = line.rsplit(" ", 1)
            normal[i] = f"{head} {int(count) - len(branches)}"
    if normal != lines:
        raise ValueError(f"Trace divergence in {original} vs {replay}")
    seat = 1 - int(key(original).split("_")[-1])
    offset = next(i for i, line in enumerate(lines) if not line.startswith("# start "))
    if land:
        from fra_mana import LANDS
        # Independently check the first move after each main-phase snapshot.
        # Mid-phase draws can change the hand before later moves.
        expected = {}
        for i, line in enumerate(lines):
            if line.startswith("# snap ") and f"Main active p{seat} " in line:
                hand = line.split(" || ")[seat+1].split(" hand [")[1].split("]")[0]
                names = {c.rsplit(":", 1)[0] for c in hand.split("; ")} & LANDS.keys()
                j = i + 1
                while j < len(lines) and lines[j].startswith("#"):
                    j += 1
                if len(names) >= 2 and j < len(lines) and f"p{seat} PlayLand(" in lines[j]:
                    expected[j] = names
        seen = set()
        for branch in branches:
            i = offset + branch["index"]
            while lines[i].startswith("#"):
                i += 1
            arms = branch["arms"]
            lands = [label(a) for a in arms if a["action"].startswith("PlayLand(")]
            raw = re.sub(r" \[\d+=.*\]$", "", arms[0]["action"])
            if (branch["seat"] != seat or i in seen or len(set(lands)) < 2
                    or len(lands) != len(set(lands))
                    or not lines[i].split(". ", 1)[1].startswith(f"p{seat} {raw}")):
                raise ValueError(f"Invalid land comparison at {original}:{i+1}")
            if i in expected and expected.pop(i) != set(lands):
                raise ValueError(f"Incomplete land menu at {original}:{i+1}")
            seen.add(i)
            yield i+1, branch, None
        if expected:
            raise ValueError(f"Missing land decisions in {original}: {expected}")
        return
    if theorix_max is not None:
        expected = {}
        for i, line in enumerate(lines):
            if f"p{seat} CastPrepareSpell" in line and re.search(r"\[\d+=Theorix Metamage\]", line):
                size = int(re.search(r"lib (\d+)/(\d+)", line)[seat+1])
                if size <= theorix_max:
                    expected[i] = size
        for branch in branches:
            i = offset + branch["index"]
            while lines[i].startswith("#"):
                i += 1
            if (branch["seat"] != seat or expected.pop(i, None) != branch["library"]
                    or len(branch["arms"]) != 2 or branch["arms"][1]["action"] != "PassPriority"
                    or branch["arms"][0]["action"] not in lines[i]):
                raise ValueError(f"Wrong prepared spell comparison at {original}:{i+1}")
            yield i+1, branch, None
        if expected:
            raise ValueError(f"Missing prepared spell decisions in {original}: {expected}")
        return
    expected = set()
    for line in lines:
        if line.startswith("# gy "):
            row = json.loads(line[5:])
            if row["seat"] == seat and len(set(row["casts"] + row["activations"])) >= 2:
                expected.add(row["turn"])
    for branch in branches:
        i = offset + branch["index"]
        audit = json.loads(lines[i].removeprefix("# gy "))
        if (branch["seat"] != seat or audit["seat"] != seat or branch["turn"] != audit["turn"]
                or len(set(audit["casts"] + audit["activations"])) < 2):
            raise ValueError(f"Wrong decision in {original}:{i+1}")
        expected.remove(branch["turn"])
        # Every available FRA source must have at least one corresponding action.
        offered = {label(a).split(" → ")[0].split(" (exile ")[0] for a in branch["arms"]}
        missing = set(audit["casts"] + audit["activations"]) - offered
        if missing:
            raise ValueError(f"Missing alternatives {missing} in {original}:{i+1}")
        actual = next(line for line in lines[i+1:] if not line.startswith("#"))
        # Named IDs are looked up after the move in traces and before in the branch.
        raw = re.sub(r" \[\d+=.*\]$", "", branch["arms"][0]["action"])
        if not actual.split(". ", 1)[1].startswith(f"p{seat} {raw}"):
            raise ValueError(f"Action mismatch in {original}:{i+1}")
        yield i+1, branch, audit
    if expected:
        raise ValueError(f"Missing turns in {original}: {expected}")


def label(arm):
    action = arm["action"]
    names = re.search(r" \[(\d+=.*)\]$", action)
    if not names:
        return action.split(" ")[0]
    text = re.sub(r"(?:^|, )\d+=", lambda m: " → " if m.start() else "", names[1])
    if arm["cost"]:
        text += " (exile " + arm["cost"] + ")"
    return text


def score(arms):
    """Select on the first half only, preferring the original move on ties."""
    n = len(arms[0]["results"])
    if n < 2 or n % 2 or any(len(a["results"]) != n for a in arms):
        raise ValueError("Expected an even number of paired outcomes")
    half = n // 2
    # A rejected move or capped game never counts as a loss.
    candidates = [a for a in arms if "X" not in a["results"][:half]]
    if not candidates or candidates[0] is not arms[0]:
        return None
    def train(arm):
        return mean(VALUE[v] for v in arm["results"][:half])
    best = max(candidates, key=train)
    test = [(VALUE[b] - VALUE[a]) for a, b in zip(arms[0]["results"][half:], best["results"][half:])
            if "X" not in (a, b)]
    if not test:
        return None
    return best, train(best) - train(arms[0]), mean(test), len(test)


def group(audit, base, best):
    if best is base:
        return "keep"
    if best["action"] == "PassPriority":
        return "wait"
    if audit["pass"]:
        return "act instead of pass"
    if not audit["chosen"]:
        return "replace non-yard play"
    if base["action"] == best["action"]:
        return "change payment"
    if label(best).split(" → ")[0].split(" (exile ")[0] == audit["chosen"]:
        return "change target"
    return "switch source"


def interval(rows):
    # Opponent-clustered sandwich SE of the per-position mean. Both seats,
    # both pairs, and repeated turns against a given opponent stay together.
    avg = mean(r["test"] for r in rows)
    residual = defaultdict(float)
    for r in rows:
        residual[r["game"].split("_")[0]] += r["test"] - avg
    k = len(residual)
    half = 1.96 * math.sqrt(k/(k-1)*sum(x*x for x in residual.values())) / len(rows) if k > 1 else math.nan
    return avg, half, k


def comparisons(arms, audit):
    """Evaluate restricted menus separately, without conditioning on the full menu winner."""
    yield "all", arms
    # Require the same verb and card ID when testing only targets or payments.
    if audit["chosen"]:
        source = arms[0]["action"].split("target:", 1)[0]
        for tag, cost in (("target only", False), ("payment only", True)):
            options = [a for a in arms[1:] if a["action"].startswith(source)
                       and (a["cost"] is not None) == cost]
            if options:
                yield tag, [arms[0], *options]
    yield ("yard in use" if audit["chosen"] else "pass in use" if audit["pass"] else "other in use"), arms


def prepared(source, replay, player, limit):
    originals, copies = index(source / player), index(replay / player)
    if originals.keys() != copies.keys():
        raise ValueError("Replay and original game sets differ")
    rows = []
    for game, path in sorted(originals.items()):
        for line, branch, _ in verify(path, copies[game], limit):
            cast, wait = [a["results"] for a in branch["arms"]]
            if len(cast) != len(wait) or not cast or "X" in cast + wait:
                raise ValueError(f"Unpaired outcomes at {path}:{line}")
            played = mean(map(VALUE.get, cast))
            passed = mean(map(VALUE.get, wait))
            rows.append(dict(game=path.name, line=line, turn=branch["turn"], library=branch["library"],
                             cast=played, passed=passed, test=passed-played,
                             cast_outcomes=cast, pass_outcomes=wait))
    if not rows:
        print(player, "no qualifying prepared spells")
        return
    with (replay / f"{player}.tsv").open("w") as f:
        writer = csv.DictWriter(f, list(rows[0]), delimiter="\t", lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)
    print(player, len(originals), "verified games")
    for name, subset in [("all", rows), ("up to six", [r for r in rows if r["library"] <= 6]),
                         ("seven or more", [r for r in rows if r["library"] > 6])]:
        if subset:
            avg, half, k = interval(subset)
            spread = f" ±{100*half:.2f} pp" if k > 1 else " pp (one opponent, no interval)"
            print(f"  {name:16} {len(subset)} boards / {k} opponents   pass minus cast {100*avg:+.2f}{spread}")


def report(source, replay, player):
    originals, copies = index(source / player), index(replay / player)
    if originals.keys() != copies.keys():
        raise ValueError("Replay and original game sets differ")
    rows = []
    tests = defaultdict(list)
    total = invalid = skipped = 0
    for game, path in sorted(originals.items()):
        for line, branch, audit in verify(path, copies[game]):
            arms = branch["arms"]
            total += sum(len(a["results"]) for a in arms)
            invalid += sum(a["results"].count("X") for a in arms)
            result = score(arms)
            if result is None:
                skipped += 1
                continue
            for name, options in comparisons(arms, audit):
                sampled = score(options)
                if sampled:
                    tests[name].append({"game": path.name, "test": sampled[2], "changed": sampled[0] is not arms[0]})
            best, train, test, pairs = result
            rows.append(dict(game=path.name, line=line, turn=branch["turn"], post=audit["post"],
                             original=label(arms[0]), selected=label(best), kind=group(audit, arms[0], best),
                             choices=len(arms), train=train, test=test, pairs=pairs,
                             baseline_outcomes=arms[0]["results"], selected_outcomes=best["results"]))
    if not rows:
        raise ValueError("No scoreable decisions")
    with (replay / f"{player}.tsv").open("w") as f:
        writer = csv.DictWriter(f, list(rows[0]), delimiter="\t", lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)
    print(f"{player} · {len(originals)} verified games · {total} continuations · {invalid} invalid · {skipped} skipped")
    for name, subset in sorted(tests.items()):
        avg, half, k = interval(subset)
        print(f"  {name:24} {len(subset):3} positions / {k:3} opponents   {100*avg:+.2f} ±{100*half:.2f} pp"
              f"  ({sum(r['changed'] for r in subset)} changes)")
    print("  Breakdown of changes in the full menu")
    for kind in ["changed", *sorted({r["kind"] for r in rows} - {"keep"})]:
        subset = [r for r in rows if r["kind"] == kind
                  or (kind == "changed" and r["kind"] != "keep")]
        if subset:
            avg, half, k = interval(subset)
            print(f"  {kind:24} {len(subset):3} positions / {k:3} opponents   {100*avg:+.2f} ±{100*half:.2f} pp")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("original", type=Path)
    parser.add_argument("replay", type=Path)
    parser.add_argument("--players", nargs="+", default=["me", "ivan_ub"])
    parser.add_argument("--theorix-max", type=int, help="Verify a CRAB_GY_THEORIX_MAX experiment")
    args = parser.parse_args()
    for name in args.players:
        if args.theorix_max is None:
            report(args.original, args.replay, name)
        else:
            prepared(args.original, args.replay, name, args.theorix_max)
