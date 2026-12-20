"""Score matched gauntlet fields, clustering by opponent across decks and seats."""
import argparse
import csv
from math import sqrt
from pathlib import Path
from statistics import mean, stdev

GROUPS = {
    "control": ("me", "ivan", "ivan_ub"),
    "splash": ("wb_splash", "ub_splash"),
    "three": ("wb_fixed", "ub_fixed", "ivan_ub_G_add6"),
    "yard": ("wb_yard", "ub_yard"),
}
DECKS = sum(GROUPS.values(), ())


def read(path, pairs):
    with path.open() as f:
        header, *raw = csv.reader(f, delimiter="\t")
    if header[0] != "opponent" or len(header) != 1 + 2*len(DECKS):
        raise ValueError(path)
    for i, name in enumerate(DECKS):
        if not (header[1+2*i].endswith(f"/{name}.txt wins") and
                header[2+2*i].endswith(f"/{name}.txt losses")):
            raise ValueError("Unmatched deck column")
    rows, missing = [], 0
    for label, *values in raw:
        scores = {}
        if len(values) != len(DECKS)*2:
            raise ValueError("Incomplete field row")
        for i, deck in enumerate(DECKS):
            w, l = map(int, values[2*i:2*i+2])
            if min(w, l) < 0 or w + l > 2*pairs:
                raise ValueError("Invalid game count")
            missing += 2*pairs - w - l
            scores[deck] = .5 + (w-l)/(4*pairs)
        for group, decks in GROUPS.items():
            scores[group] = mean(scores[d] for d in decks)
        scores["all"] = mean(scores[g] for g in GROUPS)
        rows.append((label, scores))
    return rows, missing


def paired(base, trial):
    if [label for label, _ in base] != [label for label, _ in trial] or len(base) < 2:
        raise ValueError("Unmatched opponent rows")
    for key in ["all", *GROUPS, *DECKS]:
        b = [100*r[key] for _, r in base]
        a = [100*r[key] for _, r in trial]
        diff = [x-y for x, y in zip(a, b)]
        yield key, mean(b), mean(a), mean(diff), 1.96*stdev(diff)/sqrt(len(diff))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("seed", type=int)
    parser.add_argument("models", nargs="+")
    parser.add_argument("--pairs", type=int, default=1)
    args = parser.parse_args()
    def field(name):
        return read(args.folder / f"{name}-{args.seed}.tsv", args.pairs)
    base, n = field("v9")
    print("model\tgroup\tv9_pct\ttrial_pct\tdelta_pp\tci95_half_pp\tv9_undecided_all\ttrial_undecided_all")
    for name in args.models:
        rows, m = field(name)
        for group, *numbers in paired(base, rows):
            print(name, group, *(f"{x:.3f}" for x in numbers), n, m, sep="\t")


if __name__ == "__main__":
    main()
