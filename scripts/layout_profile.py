#!/usr/bin/env python3
"""Build the link-order call graph (`scripts/layout/callgraph.<profile>.txt`)
from callgrind dumps, for `scripts/layout_build.sh`. PERF (V6), 2026-12-21.

    valgrind --tool=callgrind --demangle=no --callgrind-out-file=a.out \
        target/release/bot_ladder --bench --threads 1
    python3 scripts/layout_profile.py release a.out b.out c.out

⚠ One file per build profile, profiled on a binary of that profile: `release`
(thin LTO, one codegen unit) keeps functions out of line that `release-fast`
inlines (`compute_permanent_pass`), so a `release` graph resolves only ~41 %
of its edges in a `release-fast` binary.

Each dump's caller -> callee call counts are normalized by the dump's total, so
every workload weighs the same; the merged edges are cut to those carrying
99.9 % of the weight (the full 69 k-edge file measured no better than the
4.9 k-edge cut). Crate hashes are written as `Cs#_`: they change with the
build profile (`release` vs `release-fast`), and `layout_build.sh` fills in
the target binary's own. Profile workloads that cover what the binary runs:
the shipped file merged `--bench`, `--decks cube` and FRA `--decks sealed`
(`--a gang --b gang --games 6 --threads 1 --seed 1`); a net-leaf search cell
it never saw still gained -4.05 % cycles.
"""
import collections
import os
import re
import sys
from pathlib import Path

KEEP = float(os.environ.get("LAYOUT_KEEP", "0.999"))
DIR = Path(__file__).resolve().parent / "layout"
# A v0 crate root `Cs<base-62 hash>_<len>[_]<name>`; the hash never holds `_`.
CRATE_HASH = re.compile(r"Cs[A-Za-z0-9]+_(?=\d+[A-Za-z_])")
RECURSION = re.compile(r"'\d+$")


def edges(path):
    names, fn, cfn, calls, total = {}, None, None, None, 0
    e = collections.Counter()

    def name(v):
        m = re.match(r"\((\d+)\)(?: (.*))?", v)
        if not m:
            return v
        i, n = m.groups()
        if n:
            names[i] = n
        return names.get(i)

    for line in open(path, errors="replace"):
        if line.startswith("fn="):
            fn = name(line[3:-1])
        elif line.startswith("cfn="):
            cfn = name(line[4:-1])
        elif line.startswith("calls="):
            calls = int(line.split("=")[1].split()[0])
        elif calls is not None:
            # callgrind marks recursion cycles `name'2`; the symbol is `name`.
            fn_, cfn_ = (RECURSION.sub("", fn) if fn else fn), (RECURSION.sub("", cfn) if cfn else cfn)
            if fn_ and cfn_ and fn_ != cfn_ and fn_.startswith("_R") and cfn_.startswith("_R"):
                fn, cfn = fn_, cfn_
                e[(fn, cfn)] += calls
            calls = None
    s = sum(e.values()) or 1
    return {k: v / s for k, v in e.items()}


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    # A name gives the committed per-profile file; a path (with `/`) writes there.
    out = Path(sys.argv[1]) if "/" in sys.argv[1] else DIR / f"callgraph.{sys.argv[1]}.txt"
    merged = collections.Counter()
    for p in sys.argv[2:]:
        for k, v in edges(p).items():
            merged[k] += v
    total = sum(merged.values())
    acc, lines = 0.0, []
    for (a, b), v in merged.most_common():
        if acc >= KEEP * total:
            break
        acc += v
        lines.append(f"{CRATE_HASH.sub('Cs#_', a)} {CRATE_HASH.sub('Cs#_', b)} {max(1, int(v * 1e9))}\n")
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("".join(lines))
    print(f"{out}: {len(lines)} edges of {len(merged)}")


if __name__ == "__main__":
    main()
