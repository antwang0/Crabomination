"""Generate pool-legal splash and three-colour challengers for fra_card_eval --build --lists."""
import argparse
from collections import Counter
import csv
from itertools import product
from math import exp, log
from pathlib import Path
import re
import subprocess

from fra_mana import BASICS, TAPPED, LANDS, chance, cost, read, splits


def optimise(spells, costs, colours, available):
    """Maximise geometric mean reliability, giving each copy equal weight."""
    basics = [n for n, c in BASICS.items() if c in colours]
    duals = [n for n, pair in TAPPED.items() if set(pair) <= colours and available[n]]
    names = basics + duals
    demand = Counter()
    for card, qty in spells.items():
        demand[costs[card]] += qty
    total = 40 - spells.total()
    best = None
    for fixed in product(*(range(available[n] + 1) for n in duals)):
        if sum(fixed) > total:
            continue
        for split in splits(total - sum(fixed), len(basics)):
            counts = split + fixed
            scores = []
            for (turn, pips), copies in demand.items():
                on = chance(turn, pips, names, counts)
                late = chance(turn, pips, names, counts, delay=2)
                if not late:
                    break
                scores.append(copies * log((on + late) / 2))
            else:
                score = exp(sum(scores) / spells.total())
                if best is None or score > best[0]:
                    best = score, spells + Counter(dict(zip(names, counts)))
    if best is None:
        raise ValueError("No playable mana base")
    return best


def variants(base, available, costs, ratings, third):
    main = {c for n, c in BASICS.items() if base[n]}
    if len(main) != 2 or third in main:
        raise ValueError("Start with two basic colours and choose a new third colour")
    if any(k > available[n] for n, k in base.items() if n not in BASICS):
        raise ValueError("Starting list exceeds pool")
    spells = Counter({n: k for n, k in base.items() if n not in LANDS})
    yield "pair", *optimise(spells, costs, main, available)
    colours = main | {third}
    additions = []
    for n in (available - base).elements():
        if n not in ratings or n not in costs:
            continue
        turn, pips = costs[n]
        off = [p for p in pips if not main.intersection(p)]
        if 1 <= turn <= 6 and off and all(third in p for p in off):
            additions.append(n)
    additions.sort(key=lambda n: -ratings[n])
    cuts = sorted((n for n in spells.elements() if n in ratings), key=ratings.get)
    for count in (1, 3, 6):
        options = additions
        if count == 1:
            # A splash should be a single late pip, not an early colour commitment.
            options = [n for n in additions if costs[n][0] >= 3 and
                       sum(not main.intersection(p) for p in costs[n][1]) == 1]
        if len(options) >= count and len(cuts) >= count:
            changed = spells - Counter(cuts[:count]) + Counter(options[:count])
            yield f"add{count}", *optimise(changed, costs, colours, available)


def report(path, deck, costs):
    lands = [n for n in deck if n in LANDS]
    counts = [deck[n] for n in lands]
    with path.open("w") as f:
        writer = csv.writer(f, delimiter="\t", lineterminator="\n")
        writer.writerow(["spell", "copies", "turn", "on_curve", "two_turns_later"])
        for n, copies in deck.items():
            if n in LANDS:
                continue
            turn, pips = costs[n]
            odds = [chance(turn, pips, lands, counts, delay=d) for d in (0, 2)]
            writer.writerow([n, copies, turn, *[round(v, 6) for v in odds]])


def generate(args):
    pool = Counter()
    for line in args.pool.read_text().splitlines():
        if line.strip() and not line.startswith("#"):
            qty, card = line.split(maxsplit=1)
            pool[card] += int(qty)
    base = read(args.base)
    with args.meta.open() as f:
        costs = {}
        for row in csv.DictReader(f, delimiter="\t"):
            name = row["name"]
            if name in pool and "Land" not in row["types"]:
                try:
                    costs[name] = cost(row["cost"])
                except ValueError:
                    if name in base:
                        raise
                    print("Skipping unsupported cost for", name)
    result = subprocess.check_output([args.engine, "--build", args.pool, "--static"], text=True)
    ratings = {n: float(v) for v, n in re.findall(
        r"^[* ] ([-+]\d+\.\d+) +[WUBRG]* +\d+  (.+)$", result, re.M)}
    if not ratings:
        raise ValueError("No card ratings found in --build output")
    args.out.mkdir(parents=True, exist_ok=True)
    unknown = set(base) - LANDS.keys() - costs.keys()
    if unknown:
        raise ValueError(f"Missing or unsupported starting cards: {sorted(unknown)}")
    report(args.out / f"{args.base.stem}_original.tsv", base, costs)
    paths = []
    seen = {frozenset(base.items())}
    thirds = [args.third] if args.third != "all" else [c for n, c in BASICS.items() if not base[n]]
    for third in thirds:
        for label, score, deck in variants(base, pool, costs, ratings, third):
            key = frozenset(deck.items())
            if key in seen:
                continue
            seen.add(key)
            path = args.out / f"{args.base.stem}_{third}_{label}.txt"
            path.write_text("".join(f"{k} {n}\n" for n, k in deck.items()))
            report(path.with_suffix(".tsv"), deck, costs)
            paths.append(path)
            print(third, label, f"{score:.2%}", {n: k for n, k in deck.items() if n in LANDS},
                  "in", [n for n in (deck - base).elements() if n not in LANDS],
                  "out", [n for n in (base - deck).elements() if n not in LANDS])
    return paths


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pool", type=Path)
    parser.add_argument("base", type=Path)
    parser.add_argument("third", choices=[*BASICS.values(), "all"])
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--engine", type=Path, default=Path("target/release-fast/fra_card_eval"))
    parser.add_argument("--meta", type=Path, default=Path(".ladder/x52/card_meta.tsv"))
    parser.add_argument("--race", nargs=argparse.REMAINDER,
                        help="Race the lists with --build, forwarding remaining simulator arguments")
    args = parser.parse_args()
    paths = generate(args)
    lists = ",".join(map(str, [args.base, *paths]))
    print("--lists", lists, flush=True)
    if args.race is not None:
        subprocess.run([args.engine, "--build", args.pool, "--lists", lists, *args.race], check=True)
