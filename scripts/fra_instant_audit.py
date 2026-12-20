"""Diagnose FRA card rank reliability using the archived GIH and matched deck swaps."""
from collections import defaultdict
import csv
from itertools import combinations
import json
import re
from pathlib import Path

import numpy as np
from fra_card_eval import ranks, spearman

ROOT = Path("tournament_data")
SEARCH = ROOT / "diagnostics/search"
OUT = SEARCH / "audit"


def read(path):
    with path.open() as f:
        return list(csv.DictReader(f, delimiter="\t"))


def save(name, header, rows):
    with (OUT / (name + ".tsv")).open("w") as f:
        w = csv.writer(f, delimiter="\t", lineterminator="\n")
        w.writerow(header.split())
        w.writerows(rows)


def load(folder, cards):
    table = {}
    for row in read(folder / "matched.tsv"):
        name = row["name"]
        if name not in cards:
            continue
        key = (name, int(row["deck"]))
        if key in table:
            raise ValueError(f"Duplicate swap in {folder}: {key}")
        table[key] = (row["pair"], row["cut"], int(row["gap"]), float(row["gain"]))
    return table


def combine(a, b):
    # Treat a second field on the same original deck as a repeated observation.
    both = a.keys() & b.keys()
    if any(a[k][:-1] != b[k][:-1] for k in both):
        raise ValueError("The replacement or deck colours changed between fields")
    return {k: np.mean([t[k][-1] for t in (a, b) if k in t]) for k in sorted(a.keys() | b.keys())}


def mean_by_card(data, names):
    items = defaultdict(list)
    for (name, _), value in data.items():
        items[name].append(value)
    return np.array([np.mean(items[n]) for n in names])


def rho(a, b):
    return round(float(spearman(a, b)[0]), 4)


def grouped_rank(x):
    # Average tied ranks for each bootstrap sample, including missing cards.
    return ((x[:, :, None] > x[:, None, :]).sum(2) +
            .5 * (x[:, :, None] == x[:, None, :]).sum(2))


def bootstrap(data, names, gih, repeats=3000):
    # Shared exponential weights preserve paired decks and keep rare cards present.
    decks = sorted({j for n, j in data if n in names})
    x = np.array([[data.get((n, j), np.nan) for n in names] for j in decks])
    weights = np.random.default_rng(4831).exponential(size=(repeats, len(decks)))
    samples = (weights @ np.nan_to_num(x)) / (weights @ np.isfinite(x).astype(float))
    r = grouped_rank(samples)
    r -= r.mean(1, keepdims=True)
    g = ranks(gih)
    g -= g.mean()
    corr = r @ g / (np.linalg.norm(r, axis=1) * np.linalg.norm(g))
    return np.quantile(corr, [.025, .975]).round(3).tolist(), np.quantile(
        len(names) + .5 - r - len(names)/2, [.025, .975], axis=0)


def analyze(pilot, kind, a, b, cards, summary, detail):
    merged = combine(a, b)
    names = sorted({n for n, j in merged if kind in cards[n]["types"]})
    for scope, subset in [
        ("all", names),
        ("mono", [n for n in names if len(cards[n]["colors"]) == 1]),
        ("full", [n for n in names if sum(c == n for c, j in merged) >= (128 if pilot == "large" else 32)]),
    ]:
        common = {k for k in a.keys() & b.keys() if k[0] in subset}
        if {k[0] for k in common} != set(subset):
            raise ValueError("Missing shared deck for a card")
        first, second = [mean_by_card({k: t[k][-1] for k in sorted(common)}, subset) for t in (a, b)]
        y = [cards[n]["gih"] for n in subset]
        x = mean_by_card(merged, subset)
        bounds, rank_bounds = bootstrap(merged, subset, y)
        summary.append([pilot, kind, scope, len(subset), len(common), rho(first, second),
                        rho(first, y), rho(second, y), rho(x, y), *bounds])
        if scope != "all":
            continue
        xrank, yrank = len(x) - ranks(x), len(x) - ranks(y)
        for i, n in enumerate(subset):
            vals = [value for (c, j), value in merged.items() if c == n]
            omit = rho(np.delete(x, i), np.delete(y, i))
            detail.append([pilot, kind, n, len(vals), round(y[i], 2), yrank[i], round(first[i], 3),
                           round(second[i], 3), round(x[i], 3), xrank[i],
                           *rank_bounds[:, i].round(1), omit])


def trace_game(path):
    seat = 1 - int(path.stem.split("_")[-2])
    seen, cast, windows, ready, replies = set(), [], {}, set(), set()
    # Start the budget check at the first main snapshot with UU and three
    # untapped lands. Allow playing the third land during main phase.
    for line in path.read_text().splitlines():
        m = re.match(r"# snap T(\d+) (\w+) active p(\d)", line)
        if m:
            turn, step, active = m.groups()
            turn = int(turn)
            state = line.split(" || ")[seat+1]
            hand = state.split(" hand [")[1].split("]")[0]
            free = int(re.search(r"lands \d+/(\d+)", state)[1])
            held = "Countersculpt:2" in hand
            if held and step != "Untap":
                seen.add(turn)
            can_pay = "Countersculpt:2*" in hand and free >= 3
            if int(active) == seat and can_pay and step in ("PreCombatMain", "PostCombatMain", "End"):
                windows[turn] = True
            if int(active) != seat and step == "PreCombatMain" and turn-1 in windows and held:
                windows[turn-1] = can_pay
                ready.add(turn-1)
        if re.match(rf"\s*\d+\. p{seat} CastSpell ", line):
            card = re.search(r"\[\d+=([^,\]]+)", line)
            if card:
                cast.append((card[1], turn))
                if card[1] == "Countersculpt":
                    replies.add(turn)
    return len(seen) > 0, sum(n == "Countersculpt" for n, _ in cast), len(ready), sum(
        windows[k] for k in ready), sum(k+1 in replies for k in ready if windows[k])


def traces():
    rows = []
    keys = None
    counts = []
    for pilot in ("net67-evidence", "one-ply"):
        files = sorted((OUT / pilot).glob("*.txt"))
        games = {p.stem.rsplit("_", 1)[0] for p in files}
        if len(games) != 120 or len(files) != 120 or (keys is not None and keys != games):
            raise ValueError("Expected 120 matched trace files")
        keys = games
        totals = defaultdict(lambda: np.zeros(5, dtype=int))
        for path in files:
            totals[path.stem.split("_")[0]] += trace_game(path)
        counts.append(np.array([totals[k] for k in sorted(totals)]))
        rows.append([pilot, len(files), *counts[-1].sum(0)])
    if len(counts[0]) != 60:
        raise ValueError("Expected 60 opponents")
    idx = np.random.default_rng(4001).integers(60, size=(5000, 60))
    rates = []
    for count in counts:
        samples = count[idx].sum(1)
        rates.append(100 * samples[:, 3] / samples[:, 2])
    print("Hold rate difference, 95% opponent bootstrap", np.quantile(rates[1]-rates[0], [.025, .975]))
    save("countersculpt", "pilot games seen_games casts potential_holds held_mana spells_cast_after_hold", rows)


def direct_pairs(arms, cards):
    # A direct replacement contrast cancels the original deck's result.
    names = sorted(n for n, c in cards.items() if c["types"] == "Instant")
    rows = []
    for pilot, (a, b) in arms.items():
        by_card = defaultdict(dict)
        for (n, j), v in combine(a, b).items():
            pair, cut, gap, _ = a.get((n, j), b.get((n, j)))
            if not gap:
                by_card[n][j, cut] = v
        for left, right in combinations(names, 2):
            if cards[left]["cost"] != cards[right]["cost"]:
                continue
            if cards[right]["gih"] > cards[left]["gih"]:
                left, right = right, left
            x, y = by_card[left], by_card[right]
            diffs = [x[k] - y[k] for k in sorted(x.keys() & y.keys())]
            if len(diffs) > 1:
                rows.append([pilot, left, right, len(diffs), round(cards[left]["gih"] - cards[right]["gih"], 3),
                             round(np.mean(diffs), 3), round(1.96*np.std(diffs, ddof=1)/np.sqrt(len(diffs)), 3)])
    save("pairs", "pilot higher_GIH lower_GIH decks GIH_gap_pp gain_pp half95", rows)


def main():
    traces()
    cards = {c["name"]: c for c in json.JSONDecoder().raw_decode(
        (ROOT / "fra_pool_report.html").read_text().split("const DATA = ")[1])[0]["cards"]
             if c["gih"] is not None}
    summary, detail = [], []
    arms = {}
    for pilot in ("control", "search"):
        a, b = [load(SEARCH / (pilot + suffix), cards) for suffix in ("", "-repeat")]
        arms[pilot] = a, b
        analyze(pilot, "Instant", a, b, cards, summary, detail)
    large = [load(OUT / seed, cards) for seed in ("3881", "3911")]
    arms["large"] = large
    direct_pairs(arms, cards)
    if large[0].keys() != large[1].keys():
        raise ValueError("Unpaired large fields")
    for kind in ("Instant", "Creature"):
        analyze("large", kind, *large, cards, summary, detail)
    save("stability", "pilot type scope cards shared_swaps repeat_rho first_GIH second_GIH combined_GIH deck_low deck_high", summary)
    save("cards", "pilot type name decks GIH GIH_rank first_pp second_pp combined_pp sim_rank low_rank high_rank rho_without", detail)
    for row in summary:
        print(*row)


if __name__ == "__main__":
    main()
