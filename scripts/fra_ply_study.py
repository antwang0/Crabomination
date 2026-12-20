"""Paired comparisons for the FRA one-ply sampling and U/B decision experiments."""
import argparse
from collections import Counter
import csv
import json
from pathlib import Path
import re

import numpy as np

from fra_hidden import paired
from fra_one_ply import parse

ARMS = ("base", "full", "responses", "rest", "combat", "prompt", "land",
        "main", "other", "stack", "instant")


def field(folder, arms, lists):
    """One observation per opponent, keeping the same order and both seats."""
    reference = None
    scores = {}
    for arm in arms:
        with (folder/f"{arm}.tsv").open() as f:
            header, *data = csv.reader(f, delimiter="\t")
        names = [Path(col.removesuffix(" wins")).stem for col in header[1::2]]
        if names != lists or len(data) < 2:
            raise ValueError(f"Wrong field for {arm}")
        meta = (header, [r[0] for r in data])
        if reference is not None and meta != reference:
            raise ValueError(f"Different opponents for {arm}")
        reference = meta
        pairs = np.array([r[1:] for r in data], int).reshape(len(data), len(lists), 2)
        if np.any(pairs < 0) or np.any(pairs.sum(axis=2) != 2):
            raise ValueError(f"Undecided or unmatched games in {arm}")
        scores[arm] = pairs[:, :, 0] * 50.
    return scores


def result(a, b):
    diff = b - a
    return [round(v, 3) for v in (a.mean(), b.mean(), diff.mean(),
                                  paired(diff, np.arange(len(diff))))]


def samples(folder, extra=None):
    names = ["me", "ivan", "ivan_ub", "blue", "green"]
    scores = field(folder, ("base", "trial", "three"), names)
    groups = {"all": slice(None), "tournament": slice(3), "stress": slice(3, None)}
    groups.update({name: [i] for i, name in enumerate(names)})
    if extra is not None:
        if extra.resolve() == folder.resolve():
            raise ValueError("Duplicate field")
        more = field(extra, ("base","trial","three"), names)
        scores = {arm:np.vstack((score, more[arm])) for arm,score in scores.items()}
    prefix = "pooled-" if extra is not None else ""
    with (folder/f"{prefix}ivan.tsv").open("w") as f:
        write = csv.writer(f, delimiter="\t").writerow
        write(["pilot","ub_pct","wg_pct","wg_minus_ub","paired_half95"])
        for arm, score in scores.items():
            write([arm,*result(score[:,2], score[:,1])])
    with (folder/f"{prefix}samples.tsv").open("w") as f:
        write = csv.writer(f, delimiter="\t").writerow
        write("deck base_pct one_pct three_pct one_delta one_half95 three_delta three_half95 three_minus_one paired_half95".split())
        for name, idx in groups.items():
            a, b, c = [v[:, idx].mean(axis=1) for v in scores.values()]
            write([name, *result(a,b)[:2], round(c.mean(),3), *result(a,b)[2:],
                   *result(a,c)[2:], *result(b,c)[2:]])
    for path in [folder] + ([extra] if extra is not None else []):
        for run in ("trial", "three"):
            print(path.name, run, parse((path/f"{run}.log").read_text(), False)["all"])


def label(text):
    action = text.split(" ",1)[0].split("(",1)[0]
    if action == "SubmitDecision":
        return "prompt " + re.match(r"SubmitDecision\((\w+)", text)[1]
    match = re.search(r"\[\d+=(.*?)(?:, \d+=|\]$)", text)
    if action.startswith("Declare"):
        return action
    if action in ("ActivateAbility", "ActivateLoyaltyAbility"):
        index = re.search(r"ability_index: (\d+)", text)
        if index:
            action += "#" + index[1]
    return action + (" "+match[1] if match else "")


def changes(folder):
    changes = Counter()
    timing = Counter()
    with (folder/"full.log").open() as f:
        for line in f:
            if line.startswith("ply-change "):
                row = json.loads(line.removeprefix("ply-change "))
                changes[row["class"], label(row["before"]), label(row["after"])] += 1
                if row["class"] == "instant" and row["before"] == "PassPriority":
                    timing[row["step"], label(row["after"])] += 1
    counted = parse((folder/"full.log").read_text(), False)["all"]["changed"]
    if sum(changes.values()) != counted:
        raise ValueError("Missing overrides in the full pilot trace")
    with (folder/"casts.tsv").open("w") as f:
        write = csv.writer(f, delimiter="\t").writerow
        write(["step", "new_cast", "count"])
        for key, n in timing.most_common():
            write([*key, n])
    with (folder/"changes.tsv").open("w") as f:
        write = csv.writer(f, delimiter="\t").writerow
        write(["class", "before", "after", "changes"])
        for key, n in changes.most_common():
            write([*key, n])


def attribution(folder, confirm=False):
    arms = ("base","attack","block","combat","instant","combined") if confirm else ARMS
    scores = field(folder, arms, ["ivan_ub"])
    with (folder/"effects.tsv").open("w") as f:
        write = csv.writer(f, delimiter="\t").writerow
        write("reference pilot reference_pct pilot_pct delta_pp half95".split())
        for arm in arms[1:]:
            write(["base", arm, *result(scores["base"][:,0], scores[arm][:,0])])
        if confirm:
            for arm in ("combat", "instant"):
                write([arm, "combined", *result(scores[arm][:,0], scores["combined"][:,0])])
            return
        for arm in ("rest", "responses"):
            write([arm, "full", *result(scores[arm][:,0], scores["full"][:,0])])
    changes(folder)


def bootstrap(folder):
    """Percentile interval on the difference in rho, resampling matched cards."""
    def centered_ranks(x):
        a, b = x[:, :, None], x[:, None, :]
        return ((a > b).sum(2) - (a < b).sum(2)) * .5

    def rho(a,b):
        return (a*b).sum(1) / np.sqrt((a*a).sum(1)*(b*b).sum(1))

    with (folder/"ratings.tsv").open() as f:
        rows = [r for r in csv.DictReader(f, delimiter="\t") if r["gih_pct"]]
    idx = np.random.default_rng(2411).integers(len(rows), size=(5000,len(rows)))
    a,b,y = [centered_ranks(np.array([float(r[k]) for r in rows])[idx])
             for k in ("base_pp", "trial_pp", "gih_pct")]
    diff = rho(b,y)-rho(a,y)
    lo,hi = np.quantile(diff, [.025, .975])
    (folder/"paired-bootstrap.tsv").write_text(
        f"cards\tresamples\tlower95\tupper95\n{len(rows)}\t{len(idx)}\t{lo:.4f}\t{hi:.4f}\n")


if __name__ == "__main__":
    tasks = {"samples":samples, "ub":attribution, "ratings":bootstrap,
             "confirm":lambda folder: attribution(folder, True)}
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("task", choices=tasks)
    p.add_argument("folder", type=Path)
    p.add_argument("--extra-field", type=Path)
    args = p.parse_args()
    if args.extra_field:
        if args.task != "samples":
            p.error("--extra-field only applies to samples")
        samples(args.folder, args.extra_field)
    else:
        tasks[args.task](args.folder)
