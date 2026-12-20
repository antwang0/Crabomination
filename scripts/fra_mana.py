"""Rank basic splits for a fixed 40-card FRA list. Run from the repo root."""
import argparse
from collections import Counter
import csv
from functools import lru_cache
from itertools import product
from math import comb
from pathlib import Path
import re

BASICS = dict(zip(("Plains", "Island", "Swamp", "Mountain", "Forest"), "WUBRG"))
TAPPED = {"Transformative Commons": "UG", "Vigorbloom Annex": "WG",
          "Stingerquill Annex": "BR", "Innovative Commons": "UR",
          "Fatehold Annex": "WU", "Konstrari Annex": "RG",
          "Theorix Annex": "UB", "Meticulous Commons": "WB",
          "Dedicated Commons": "RW", "Formidable Commons": "BG"}
LANDS = BASICS | TAPPED


def read(path):
    cards = Counter()
    for line in path.read_text().splitlines():
        if line.strip() and not line.startswith("#"):
            qty, name = line.split(maxsplit=1)
            cards[name] += int(qty)
    if cards.total() != 40 or min(cards.values()) <= 0:
        raise ValueError(f"Expected a 40-card list in {path}")
    return cards


def cost(text):
    tokens = re.findall(r"\{([^}]+)\}", text)
    if not tokens or any(not re.fullmatch(r"[WUBRG](/[WUBRG])?|[0-9]+|X", s) for s in tokens):
        raise ValueError(f"Unsupported mana cost {text!r}")
    pips = tuple(s.replace("/", "") for s in tokens if not s.isdigit() and s != "X")
    # X=1 is the smallest useful Guiding Hydra.
    return sum(int(s) for s in tokens if s.isdigit()) + len(pips) + tokens.count("X"), pips


def payable(pips, sources, tap_limit):
    """Match distinct lands to coloured pips, conserving untapped sources for generic mana."""
    if not pips:
        return True
    for name in set(sources):
        if set(pips[0]).intersection(LANDS[name]) and (name in BASICS or tap_limit):
            rest = list(sources)
            rest.remove(name)
            if payable(pips[1:], rest, tap_limit - int(name in TAPPED)):
                return True
    return False


def chance(turn, pips, names, lands, delay=0):
    """Mana available by cost + delay on the play, holding one spell.

    Group interchangeable sources by the pips they can pay and entry delay.
    A tapped final draw cannot contribute. With a spare turn even an
    all-tapped sequence can pay, provided enough lands were seen earlier.
    """
    groups = Counter()
    for name, n in zip(names, lands):
        if n:
            mask = tuple(i for i, pip in enumerate(pips) if set(pip).intersection(LANDS[name]))
            groups[name in TAPPED, mask] += n
    return _chance(turn, len(pips), tuple(sorted(groups.items())), delay)


@lru_cache(maxsize=100000)
def _chance(turn, num_pips, groups, delay):
    seen = 5 + turn + delay
    spells = 39 - sum(n for _, n in groups)
    full = (1 << num_pips) - 1

    # State is the set of reachable paid-pip masks, encoded as a bitset.
    # Use each land at most once, including when it matches two colours.
    @lru_cache(None)
    def cover(state, mask, copies):
        for _ in range(copies):
            before = state
            for i in mask:
                bit = 1 << i
                for paid in range(full + 1):
                    if before & (1 << paid) and not paid & bit:
                        state |= 1 << (paid | bit)
            if state == before:
                break
        return state

    # For an on-curve cost we must use at least one basic, and at
    # most turn - 1 tapped lands. Force one basic to be used for a pip
    # if there is no generic mana. See enumeration below.
    total = 0
    def feasible(counts):
        if sum(counts) < turn:
            return False
        state = 1
        basic = False
        for ((tapped, mask), _), k in zip(groups, counts):
            if k and not tapped:
                basic = True
            state = cover(state, mask, k)
        if not delay and (not basic or (num_pips == turn and
                not any(k and mask for ((tapped, mask), _), k in zip(groups, counts) if not tapped))):
            return False
        return bool(state & (1 << full))

    for counts in product(*(range(min(n, seen) + 1) for _, n in groups)):
        other = seen - sum(counts)
        if other < 0 or other > spells or not feasible(counts):
            continue
        weight = comb(spells, other)
        usable = seen
        for i, (((tapped, _), n), k) in enumerate(zip(groups, counts)):
            weight *= comb(n, k)
            if k and tapped and turn + delay > 1:
                before = list(counts)
                before[i] -= 1
                if not feasible(before):
                    usable -= k
        total += weight * usable
    return total / (seen * comb(39, seen))


def splits(total, n):
    if n == 1:
        yield (total,)
    else:
        for first in range(total + 1):
            for rest in splits(total - first, n - 1):
                yield (first, *rest)


def rank(deck, metadata):
    spells = {n: cost(metadata[n]) for n in deck if n not in LANDS}
    # A hybrid already payable in a main colour doesn't force a new basic.
    required = {p for _, pips in spells.values() for p in pips if len(p) == 1}
    basics = [n for n in BASICS if deck[n] or BASICS[n] in required]
    if not basics or len(basics) > 3:
        raise ValueError("This screen supports one to three basic land types")
    fixed = [n for n in deck if n in TAPPED]
    names = tuple(basics + fixed)
    original = tuple(deck[n] for n in names)
    rows = []
    for split in splits(sum(original[:len(basics)]), len(basics)):
        lands = split + original[len(basics):]
        odds = {c: chance(*c, names, lands) for c in set(spells.values()) if 1 <= c[0] <= 6}
        values = {n: odds[c] for n, c in spells.items() if c in odds}
        score = sum(deck[n] * v for n, v in values.items()) / sum(deck[n] for n in values)
        rows.append((score, lands, values))
    rows.sort(key=lambda r: (-r[0], sum(abs(x - y) for x, y in zip(original, r[1]))))
    return names, original, rows


def choose(rows, original, max_drop):
    current = next(r for r in rows if r[1] == original)
    return next(r for r in rows if all(r[2][n] >= v - max_drop for n, v in current[2].items()))


def screen(path, metadata, out, max_drop):
    deck = read(path)
    names, original, rows = rank(deck, metadata)
    current = next(r for r in rows if r[1] == original)
    best = choose(rows, original, max_drop)
    print(path.stem, "/".join(names), original, "->", best[1], f"{current[0]:.2%} -> {best[0]:.2%}")
    for name, before in current[2].items():
        after = best[2][name]
        if after < before - .05:
            print(f"  {name} loses over five points: {before:.1%} -> {after:.1%}")
    with (out / (path.stem + ".tsv")).open("w") as f:
        writer = csv.writer(f, delimiter="\t", lineterminator="\n")
        writer.writerow([*names, "mean", *best[2]])
        for score, lands, values in rows:
            writer.writerow([*lands, round(score, 6), *[round(v, 6) for v in values.values()]])
    for n, k in zip(names, best[1]):
        deck[n] = k
    (out / (path.stem + "_split.txt")).write_text("".join(f"{k} {n}\n" for n, k in deck.items() if k))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("decks", type=Path, nargs="+")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--meta", type=Path, default=Path(".ladder/x52/card_meta.tsv"))
    parser.add_argument("--max-drop", type=float, default=.05,
                        help="Largest allowed per-spell probability loss vs original (1 disables)")
    args = parser.parse_args()
    if not 0 <= args.max_drop <= 1:
        parser.error("max-drop must be in [0,1]")
    args.out.mkdir(parents=True, exist_ok=True)
    with args.meta.open() as f:
        metadata = {r["name"]: r["cost"] for r in csv.DictReader(f, delimiter="\t")}
    for path in args.decks:
        screen(path, metadata, args.out, args.max_drop)
