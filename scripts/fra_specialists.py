"""Split verified graveyard branches into single-choice training problems."""
import argparse
from collections import Counter, defaultdict
import csv
import json
from pathlib import Path
import re
import subprocess

import numpy as np

from fra_decisions import encode_action
from fra_replay import VALUE, index, label, verify
from fra_v10 import arrays, predict, train


def menus(arms, audit):
    live = set(audit["casts"] + audit["activations"])
    passed = next((i for i, a in enumerate(arms) if a["action"] == "PassPriority"), None)
    targets, payments = defaultdict(list), defaultdict(list)
    for i, a in enumerate(arms):
        if a["features"]["kind"] not in ("activate", "flashback"):
            continue
        if label(a).split(" → ")[0].split(" (exile ")[0] not in live:
            continue
        raw = re.sub(r" \[\d+=.*\]$", "", a["action"])
        payments[raw].append(i)
        if a["cost"] is not None:
            continue
        if passed is not None:
            yield "timing", [i, passed]
        # Keep instance, mode, ability, X and all additional targets fixed.
        key = re.sub(r"target: Some\(.*?\), additional_targets:", "target: *, additional_targets:", raw)
        if key != raw:
            targets[key].append(i)
    for group in targets.values():
        if len(group) > 1:
            yield "target", group
    for group in payments.values():
        default = [i for i in group if arms[i]["cost"] is None]
        others = [i for i in group if arms[i]["cost"] is not None]
        if default and others:
            yield "payment", default[:1] + others


def complete(arms):
    lengths = {len(a["results"]) for a in arms}
    return len(lengths) == 1 and 0 not in lengths and all(
        set(a["results"]) <= VALUE.keys() for a in arms)


def collect(roots, split):
    rows, opponents = [], set()
    skipped = 0
    for root in roots:
        for deck in sorted((root / "yard" / split).iterdir()):
            original, replay = index(deck / "original"), index(deck / "replay")
            if original.keys() != replay.keys():
                raise ValueError(f"Unpaired traces in {deck}")
            for game in sorted(original):
                opponents.add(game.split("_")[0])
                for line, branch, audit in verify(original[game], replay[game]):
                    arms = branch["arms"]
                    if not complete(arms):
                        skipped += 1
                        continue
                    groups = list(menus(arms, audit))
                    counts = Counter(task for task, _ in groups)
                    for task, indices in groups:
                        actions = [encode_action(arms[i], branch["state"]) for i in indices]
                        row = dict(version=1, state=branch["state"], actions=actions, weight=1/counts[task])
                        meta = dict(task=task, root=f"{deck.name}/{game}/{line}", pilot=indices[0] == 0,
                                    indices=indices, order=repr(list(range(len(indices)))),
                                    menu=[label(arms[i]) for i in indices],
                                    outcomes=[arms[i]["results"] for i in indices])
                        rows.append((row, meta))
    print(split, len(opponents), "opponents,", skipped, "incomplete roots skipped")
    return rows, opponents


def evaluate(model, rows, data):
    x, y, original, sizes, start, _ = data
    score = predict(model, x).mean(axis=1)
    best = np.array([i + score[i:i+n].argmax() for i, n in zip(start, sizes)])
    chosen = np.where(score[best] > score[original] + model["margin"], best, original)
    pilot = np.array([m["pilot"] for _, m in rows])
    gains = y[chosen] - y[original]
    # On unchosen plays there is no pilot decision to beat. Compare raw
    # rankings with a uniform choice, averaging within each position first.
    conditional = defaultdict(list)
    for (_, meta), gain in zip(rows, y[best] - np.add.reduceat(y, start)/sizes):
        if not meta["pilot"]:
            conditional[meta["root"]].append(gain)
    print("pilot changes", sum(pilot & (chosen != original)), "of", sum(pilot),
          "gain_pp", round(100*gains[pilot].mean(), 3) if pilot.any() else None,
          "conditional roots", len(conditional), "vs_uniform_pp",
          round(100*np.mean([np.mean(v) for v in conditional.values()]), 3) if conditional else None)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("roots", nargs="+", type=Path)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    training, seen = collect(args.roots, "train")
    validation, held = collect(args.roots, "valid")
    if seen & held:
        raise ValueError("Opponent overlap across splits")
    datasets = []
    for split, rows in (("train", training), ("valid", validation)):
        path = args.out / f"{split}.jsonl"
        with path.open("w") as data, path.with_suffix(".tsv").open("w") as audit:
            writer = csv.DictWriter(audit, fieldnames=list(rows[0][1]), delimiter="\t")
            writer.writeheader()
            for row, meta in rows:
                print(json.dumps(row, allow_nan=False), file=data)
                writer.writerow(meta)
        base = subprocess.check_output(["target/release-fast/examples/decision_baseline",
                                        "nets/fra-v9-s43.safetensors", path], text=True)
        datasets.append(list(zip(rows, np.fromstring(base, sep="\n"), strict=True)))
    for task in ("target", "payment", "timing"):
        batches = []
        for split, dataset in zip(("train", "valid"), datasets):
            rows, base = zip(*[(r, p) for r, p in dataset if r[1]["task"] == task])
            print(task, split, len({m["root"] for _, m in rows}), "roots", len(rows),
                  "menus", sum(m["pilot"] for _, m in rows), "pilot")
            if split == "train":
                counts = Counter(i for r, _ in rows for a in r["actions"] for i in a["cards"] if i)
                ids = sorted(i for i, n in counts.items() if n >= 3)
            batches.append((arrays(rows, base, ids), rows))
        model = train(*batches[0], "specialist", ids)
        model.update(task=task, mana=False)
        (args.out / f"{task}.json").write_text(json.dumps(model, allow_nan=False) + "\n")
        evaluate(model, batches[1][1], batches[1][0])


if __name__ == "__main__":
    main()
