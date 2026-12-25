#!/usr/bin/env python3
"""Cards whose definition lacks what their wording nearly always comes with.

    target/debug/dump_cards --grep "" > all.tsv
    scripts/phrase_census.py all.tsv [--min-count 12] [--max-miss 0.07] [--names-out names.txt]
    scripts/oracle_beside_def.py all.tsv --names names.txt --slim

For each 1-4 word phrase of the printed texts, the definition tokens that go with it (lift 5+) are
found greedily; where they cover nearly every card with the phrase, the few left over are listed.
A card on a one-off effect (a token six cards or fewer use) is left out: the effect explains it.
Reading the first 837 names found ~40 wrong cards, the next 1,313 ~30, where a blind read of the
catalog ran at 1 % (two-hundred-twenty-third). It takes about half a minute.
"""
import argparse
import collections
import json
import re

import oracle_beside_def as obd

WORDS = re.compile(r"[a-z~{}m'+/\-0-9]+")
NUMBER = re.compile(r"\d+|two|three|four|five|six|seven|eight|nine|ten")


def phrases(name, card):
    faces = [f for f in card.get("card_faces") or [card] if isinstance(f, dict)]
    text = re.sub(r"\([^)]*\)", "", "\n".join(f.get("oracle_text") or "" for f in faces)).lower()
    for own in (name.lower(), name.split(",")[0].lower(), name.split(" // ")[0].lower()):
        text = text.replace(own, "~")
    text = re.sub(r"\{[^}]*\}", " {m} ", text.replace("’", "'"))
    out = set()
    for sentence in re.split(r'[.\n:;"•—]', text):
        words = ["#" if NUMBER.fullmatch(w) else w for w in WORDS.findall(sentence)]
        out.update(" ".join(words[j:j + k]) for k in range(1, 5) for j in range(len(words) - k + 1))
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("dump")
    ap.add_argument("--min-count", type=int, default=12, help="cards that must print a phrase")
    ap.add_argument("--max-miss", type=float, default=0.07, help="share of them that may lack its tokens")
    ap.add_argument("--names-out", help="also write the names, one a line")
    args = ap.parse_args()

    oracle = json.loads((obd.ROOT / "scripts/.scryfall_cache.json").read_text())
    names, tokens, having = [], [], collections.defaultdict(list)
    seen = set()
    for line in open(args.dump, errors="replace"):
        name, _, d = line.partition("\t")
        if name in seen or not isinstance(oracle.get(name), dict):
            continue
        seen.add(name)
        for p in phrases(name, oracle[name]):
            having[p].append(len(names))
        body = re.sub(r'(description|name): "(?:[^"\\]|\\.)*"', " ", obd.compact(d))
        names.append(name)
        tokens.append(set(re.findall(r"[A-Za-z_]\w+", body)))
    used = collections.Counter(t for s in tokens for t in s)
    one_off = [any(used[t] <= 6 and t[0].isupper() for t in s) for s in tokens]

    found = collections.defaultdict(list)
    for phrase, ids in having.items():
        n = len(ids)
        if not args.min_count <= n <= 2500:
            continue
        left, cover = ids, []
        for _ in range(5):
            counts = collections.Counter(t for i in left for t in tokens[i])
            best = max(
                (t for t, k in counts.items()
                 if k >= max(2, 0.08 * len(left)) and k / len(left) >= 5 * used[t] / len(names)),
                key=lambda t: (counts[t], t), default=None)
            if best is None:
                break
            cover.append(best)
            left = [i for i in left if best not in tokens[i]]
            if not left:
                break
        if 1 <= len(left) <= max(1, min(40, n * args.max_miss)):
            for i in left:
                if not one_off[i]:
                    found[names[i]].append((n / len(left), phrase, "/".join(cover[:3])))
    ranked = sorted(found.items(), key=lambda kv: (-max(kv[1])[0], kv[0]))
    for name, why in ranked:
        why.sort(reverse=True)
        print(name, "|", "; ".join(f"{p} -> {c}" for _, p, c in why[:2]))
    if args.names_out:
        open(args.names_out, "w").write("\n".join(n for n, _ in ranked) + "\n")


if __name__ == "__main__":
    main()
