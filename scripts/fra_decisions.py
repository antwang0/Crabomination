"""Verify FRA decision experiments and emit V10 action batches plus an audit trail."""
import argparse
from collections import Counter, defaultdict
import csv
import json
from pathlib import Path
from random import Random
from statistics import mean
from tempfile import TemporaryDirectory

from fra_replay import VALUE, index, interval, label, score, verify

KINDS = "land pass spell activate flashback prepare other".split()
COLOURS = "WUBRG"
SCALES = dict(tapped=1, untapped=10, fixing=5, live_fixing=5, now=7, next=7,
              stranded=10, flashback=5, yard_cast=5, yard_activate=5, creatures=10,
              best_creature_mv=10, yard_target_mv=10, exile_options=10, payment_mv=10,
              payment_live=1, mill=5, draw=5, library=40, draws_left=40,
              opp_library=40, low_after=1, revival_targets=5)
MASKS = ["available", "refreshed", "missing"]
NAMES = KINDS + [f"{name}_{c}" for name in MASKS for c in COLOURS] + list(SCALES)


def encode_action(arm, state):
    f = arm["features"]
    # G_GY_SELF, printed mana value / 8 and creature flag in V9.
    yard = [dict(features) for _, features in state["groups"][3]]
    eligible = sum(c.get(1, 0) == 1 and c.get(0, 0) <= 3/8 for c in yard)
    scalar = dict(f, revival_targets=eligible, now=len(f["now"]), next=len(f["next"]),
                  opp_library=round(state["global"][5]*40), low_after=f["draws_left"] <= 2)
    x = [float(f["kind"] == k) for k in KINDS]
    x += [n/10 for name in MASKS for n in f[name]]
    x += [scalar[name]/scale for name, scale in SCALES.items()]
    results = arm["results"]
    return dict(enabled=[f["now"], f["next"]], cards=[f[k] for k in ("source", "target", "payment")], features=x,
                value=mean(VALUE[v] for v in results), visits=len(results))


def tags(original, alternative, doubles):
    """Overlapping mechanisms. These describe opportunities, not causal proof."""
    a, b = original["features"], alternative["features"]
    result = set()
    enabled = set(b["now"]) - set(a["now"])
    future = set(b["next"]) - set(a["next"])
    if a["tapped"] != b["tapped"]:
        result.add("tap")
    if enabled:
        result.add("delay")
    if future:
        result.add("future")
    if doubles.intersection(enabled | future):
        result.add("double")
    if any(x == 0 and y > 0 and missing > 0 for x, y, missing in
           zip(a["refreshed"], b["refreshed"], a["missing"])):
        result.add("missing")
    return result


def cast_first(arms):
    """Fixed, outcome-blind comparison. Keep the pilot's choice on ties."""
    def priority(arm):
        f = arm["features"]
        return len(f["now"]), len(f["next"]), -f["stranded"]

    return max(arms, key=priority)


def example(branch, ident, split, doubles):
    arms = branch["arms"]
    if any("X" in a["results"] for a in arms):
        return None
    best, train, test, _ = score(arms)
    base = arms[0]
    # Prioritise only large, replicated gains. Keep null cases and imperfect
    # pilots in the sample. Validation weights never use labels.
    hard = train >= .25 and test >= .25
    actions = [encode_action(a, branch["state"]) for a in arms]
    order = list(range(len(arms)))
    Random(ident).shuffle(order)
    row = dict(version=1, state=branch["state"], actions=[actions[i] for i in order],
               weight=2 if hard and split == "train" else 1)
    f, b = base["features"], best["features"]
    possible = set().union(*(tags(base, a, doubles) for a in arms[1:]))
    details = dict(turn=branch["turn"], actual=label(base), selected=label(best),
                   kind=f["kind"], changed=best is not base, screen=train, test=test,
                   hard=hard, possible=" ".join(sorted(possible)),
                   selected_tags=" ".join(sorted(tags(base, best, doubles))),
                   enabled=" | ".join(sorted(set(b["now"]) - set(f["now"]))),
                   future=" | ".join(sorted(set(b["next"]) - set(f["next"]))),
                   order=order, menu=[label(a) for a in arms], outcomes=[a["results"] for a in arms])
    if f["kind"] == "land" and all(a["features"]["kind"] == "land" for a in arms):
        fixed = cast_first(arms)
        details.update(rule=label(fixed), rule_change=fixed is not base,
                       rule_gain=mean(VALUE[b] - VALUE[a] for a, b in
                                      zip(base["results"], fixed["results"])))
    return row, details


def summarize(rows):
    groups = defaultdict(list)
    for r in rows:
        group = r["category"]
        if group == "land" and r["kind"] != "land":
            group = "deferred"
        groups[group].append(r)
        if group == "land":
            groups["land " + r["deck"]].append(r)
            family = ("control" if r["deck"] in ("me", "ivan", "ivan_ub")
                      else "splash" if r["deck"].endswith("splash") else "three")
            groups[family].append(r)
            if "rule" in r:
                fixed = dict(r, test=r["rule_gain"], changed=r["rule_change"], hard=False)
                groups["rule all"].append(fixed)
                groups["rule " + family].append(fixed)
            for flag in r["possible"].split():
                groups["opportunity " + flag].append(r)
    for name, subset in sorted(groups.items()):
        avg, half, k = interval(subset)
        spread = f"±{100*half:4.2f}" if k > 1 else "(one opponent)"
        flags = "" if name.startswith("rule ") else f"  {sum(r['hard'] for r in subset)} replicated"
        print(f"{name:24} {len(subset):4} roots {k:3} opponents "
              f"{sum(r['changed'] for r in subset):4} changes "
              f"{100*avg:+5.2f} {spread} pp{flags}")


def confirm(row, audit, original, folder, game, line):
    """Use only the 64 new deals to label a shortlisted training decision."""
    path = index(folder / game.split("_")[0])[game]
    extra = next(b for i, b, _ in verify(original, path, land=True) if i == line)
    results = []
    for a, old, name in zip(extra["arms"], audit["outcomes"], audit["menu"], strict=True):
        new = a["results"]
        if len(old) != 12 or len(new) != 76 or new[:12] != old or label(a) != name or "X" in new:
            raise ValueError(f"Unmatched confirmation {game}:{line}")
        results.append(new[12:])
    values = [mean(map(VALUE.get, r)) for r in results]
    for a, idx in zip(row["actions"], audit["order"], strict=True):
        a.update(value=values[idx], visits=64)
    gain = values[audit["menu"].index(audit["selected"])] - values[0]
    audit.update(confirmation=gain, extra=results)
    row["weight"] = 2 if gain >= .10 else 1


def process(raw, out, doubles, confirmations=None):
    combined = []
    out.mkdir(parents=True, exist_ok=True)
    (out / "schema.json").write_text(json.dumps(dict(version=1, features=NAMES,
        cards=["source", "target", "payment"], enabled=["now", "next"], scales=SCALES, mask_scale=10), indent=2)+"\n")
    opponents = {}
    for split in ("train", "valid"):
        rows = []
        games = Counter()
        skipped = totals = n_actions = 0
        with (out / f"{split}.jsonl").open("w") as f:
            for folder in sorted(raw.glob(f"*/{split}/*")):
                category, _, deck = folder.relative_to(raw).parts
                originals, copies = index(folder/"original"), index(folder/"replay")
                if originals.keys() != copies.keys():
                    raise ValueError(f"Missing games in {folder}")
                for game, path in sorted(originals.items()):
                    opponent = game.split("_")[0]
                    if opponents.setdefault(opponent, split) != split:
                        raise ValueError("Field overlap between training and validation")
                    games[category] += 1
                    for line, branch, _ in verify(path, copies[game], 8 if category == "mill" else None,
                                                  land=category == "land"):
                        ident = f"{category}/{deck}/{game}/{line}"
                        pair = example(branch, ident, split, doubles)
                        if not pair:
                            skipped += 1
                            continue
                        row, audit = pair
                        if confirmations and split == "train" and category == "land" and audit["hard"]:
                            confirm(row, audit, path, confirmations/deck, game, line)
                        audit["weight"] = row["weight"]
                        totals += sum(len(a["results"]) for a in branch["arms"])
                        totals += sum(map(len, audit.get("extra", [])))
                        n_actions += len(row["actions"])
                        rows.append(dict(category=category, deck=deck, game=game, line=line, **audit))
                        f.write(json.dumps(row, separators=(",", ":"), allow_nan=False)+"\n")
        if not rows:
            raise ValueError(f"No {split} roots")
        with (out / f"{split}.tsv").open("w") as f:
            writer = csv.DictWriter(f, list(dict.fromkeys(k for r in rows for k in r)), delimiter="\t", lineterminator="\n")
            writer.writeheader()
            writer.writerows(rows)
        print(split, dict(games), "verified games", len(rows), "roots", n_actions, "actions",
              totals, "continuations", skipped, "incomplete roots excluded")
        confirmed = [r for r in rows if "confirmation" in r]
        if confirmed:
            print(len(confirmed), "land confirmations,",
                  sum(r["weight"] == 2 for r in confirmed), "retained extra weight")
        summarize(rows)
        combined.extend(rows)
    print("Pooled diagnostic only")
    summarize(combined)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("raw", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--confirmations", type=Path)
    parser.add_argument("--meta", type=Path, default=Path(".ladder/x52/card_meta.tsv"))
    args = parser.parse_args()
    doubles = set()
    with args.meta.open() as f:
        for row in csv.DictReader(f, delimiter="\t"):
            if any(row["cost"].count("{"+c+"}") >= 2 for c in COLOURS):
                doubles.add(row["name"])
    # Stage files alongside their destination. A missing replay or malformed
    # record must not overwrite a previously verified split.
    args.out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=args.out) as staging:
        process(args.raw, Path(staging), doubles, args.confirmations)
        for path in Path(staging).iterdir():
            path.replace(args.out / path.name)
