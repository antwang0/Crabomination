#!/usr/bin/env bash
# Relink a binary with its hot call pairs adjacent: lld's
# `--call-graph-ordering-file` fed `scripts/layout/callgraph.<profile>.txt`. PERF (V6),
# 2026-12-21. **Opt-in**, like `pgo_build.sh`: an ordered binary's speed
# depends on the profiled workloads, so it is never a PERF baseline and is
# only ever compared to another ordered binary. Instructions and outcomes are
# unchanged (a link-order change), so it is safe for gate cells and trainer
# actors, whose results are build-invariant.
#
#   scripts/layout_build.sh                         # bot_ladder, release
#   scripts/layout_build.sh selfplay_train release-fast
#   LAYOUT_CARGO_ARGS="--features cuda" scripts/layout_build.sh selfplay_train release-fast
#
# Measured at 7be4e235d on the 7900X3D (`perf_stat.py --cpus 7`, ABBA):
# cycles fixed -5.25 / cube -4.36 / FRA sealed -3.64 %, never-profiled SOS
# sealed -4.69 %, a net-leaf search cell -4.05 %, `selfplay_train` FRA actors
# -2.02 % (release-fast, file profiled on release); iTLB misses -55..-64 %;
# paired `bench_ab.py` +6.1 % games/s at 23 threads.
#
# Steps: a plain build (to read the binary's crate hashes), the call graph
# with those hashes filled in, then `cargo rustc` relinking the bin crate with
# lld and the file (`CRAB_LINKER=lld`; mold has no such option). The result is
# copied to `target/<profile>/<bin>-layout`, and the plain binary is rebuilt
# so `target/<profile>/<bin>` stays the unordered one (under `release` that
# is a second thin-LTO bin rebuild, ~10 min).
#
# Refresh the call graph with `scripts/layout_profile.py` when the engine's
# hot set moves (it reports how many of its edges still resolve here; below
# ~90 % it is stale).
set -euo pipefail
BIN=${1:-bot_ladder}
PROFILE=${2:-release}
case "$BIN" in
  selfplay_train | table_train | deck_policy_train | deck_value_train) PKG=crabomination_ml ;;
  *) PKG=crabomination ;;
esac
# shellcheck disable=SC2206
EXTRA=(${LAYOUT_CARGO_ARGS:-})
R=$(cd "$(dirname "$0")/.." && pwd)
cd "$R"
OUTDIR=$R/target/$PROFILE
GRAPH=$OUTDIR/$BIN.callgraph
SRC=$R/scripts/layout/callgraph.$PROFILE.txt
[ -f "$SRC" ] || { echo "layout: no $SRC — profile a $PROFILE binary with scripts/layout_profile.py first" >&2; exit 1; }

cargo build --profile "$PROFILE" -p "$PKG" --bin "$BIN" "${EXTRA[@]}"

python3 - "$SRC" "$OUTDIR/$BIN" "$GRAPH" <<'PY'
import re, subprocess, sys
src, binary, out = sys.argv[1:]
syms = subprocess.run(["nm", "--defined-only", binary], capture_output=True, text=True, check=True).stdout
have = {l.split()[-1] for l in syms.splitlines() if l}
votes = {}
# v0: `Cs<hash>_<len>[_]<ident>`, the `_` separator present iff the ident
# starts with `_` or a digit (`7___rustc` is `__rustc`).
for h, n, name in re.findall(r"Cs([A-Za-z0-9]+)_(\d+)_?([A-Za-z0-9_]+)", syms):
    name = name[: int(n)]
    votes.setdefault(name, {}).setdefault(h, 0)
    votes[name][h] += 1
hashes = {k: max(v, key=v.get) for k, v in votes.items()}
hole = re.compile(r"Cs#_(\d+)(_?)")
def fill(sym):
    out, pos = [], 0
    for m in hole.finditer(sym):
        if m.start() < pos:
            continue
        n = int(m.group(1))
        name = sym[m.end() : m.end() + n]
        h = hashes.get(name)
        out.append(sym[pos : m.start()])
        out.append(f"Cs{h}_{m.group(1)}{m.group(2)}" if h else m.group(0))
        pos = m.end()
    out.append(sym[pos:])
    return "".join(out)
# A local symbol's `.llvm.<n>` suffix differs per build: match without it.
LLVM = re.compile(r"\.llvm\.\d+$")
bare = {}
for s_ in have:
    bare.setdefault(LLVM.sub("", s_), s_)
def resolve(sym):
    sym = fill(sym)
    return sym if sym in have else bare.get(LLVM.sub("", sym))
kept = total = 0
with open(out, "w") as o:
    for line in open(src):
        a, b, w = line.split()
        total += 1
        a, b = resolve(a), resolve(b)
        if a and b:
            o.write(f"{a} {b} {w}\n")
            kept += 1
print(f"layout: {kept} of {total} call-graph edges resolve in {binary}", file=sys.stderr)
if kept < 0.9 * total:
    print("layout: under 90 % — the call graph is stale for this build; refresh it with scripts/layout_profile.py", file=sys.stderr)
PY

CRAB_LINKER=lld cargo rustc --profile "$PROFILE" -p "$PKG" --bin "$BIN" "${EXTRA[@]}" -- \
  -C "link-arg=-Wl,--call-graph-ordering-file=$GRAPH"
cp "$OUTDIR/$BIN" "$OUTDIR/$BIN-layout"
echo "layout: $OUTDIR/$BIN-layout" >&2

# Put the plain binary back under its usual name.
cargo build --profile "$PROFILE" -p "$PKG" --bin "$BIN" "${EXTRA[@]}"
