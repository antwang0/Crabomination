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
# Measured at 7be4e235d on the 7900X3D (`perf_stat.py --cpus 7`, ABBA), PERF
# `(-382)`: release `bot_ladder` cycles -4.2..-5.6 % (incl. pools and a
# net-leaf search cell it was never profiled on), +7.3 % games/s at 23
# threads; release-fast `selfplay_train` actors -5.5..-6.5 %. On top of PGO
# (`scripts/pgo_build.sh`), with a graph profiled on the PGO binary: see
# PERF (V2) for the stacked numbers.
#
# Steps: a plain build (to read the binary's crate hashes), the call graph
# with those hashes filled in, then the bin's source touched and the same
# `cargo build --bin` rerun linking with lld and the file (`CRAB_LINKER=lld`
# `CRAB_LINK_ARGS`, read by `.cargo/mold-cc`; mold has no such option). Same
# command as `pgo_build.sh`, so the two stack: run this with that script's
# `CARGO_TARGET_DIR` and `RUSTFLAGS="-Cprofile-use=..."` and
# `CARGO_INCREMENTAL=0` (`-p` would scope features differently and drop most
# of the profile, PERF (V2)), plus `LAYOUT_GRAPH`. The result is copied to
# `<target>/<profile>/<bin>-layout`, and the plain binary is rebuilt so
# `<target>/<profile>/<bin>` stays the unordered one (each relink recompiles
# only the bin crate: seconds under release-fast, ~10 min under thin-LTO
# release).
#
# Refresh the call graph with `scripts/layout_profile.py` when the engine's
# hot set moves (it reports how many of its edges still resolve here; below
# ~90 % it is stale).
set -euo pipefail
BIN=${1:-bot_ladder}
PROFILE=${2:-release}
# shellcheck disable=SC2206
EXTRA=(${LAYOUT_CARGO_ARGS:-})
R=$(cd "$(dirname "$0")/.." && pwd)
cd "$R"
# The bin's own source: touched to make cargo recompile and relink only it.
SRCFILE=$(ls "$R"/*/src/bin/"$BIN".rs "$R"/*/src/bin/"$BIN"/main.rs 2>/dev/null | head -1 || true)
[ -n "$SRCFILE" ] || { echo "layout: no source for bin $BIN" >&2; exit 1; }
OUTDIR=${CARGO_TARGET_DIR:-$R/target}/$PROFILE
GRAPH=$OUTDIR/$BIN.callgraph
# LAYOUT_GRAPH overrides the committed file (a PGO build wants one profiled on
# itself, which belongs next to its uncommitted .profdata, PERF (V2)).
SRC=${LAYOUT_GRAPH:-$R/scripts/layout/callgraph.$PROFILE.txt}
[ -f "$SRC" ] || { echo "layout: no $SRC — profile a $PROFILE binary with scripts/layout_profile.py first" >&2; exit 1; }

cargo build --profile "$PROFILE" --bin "$BIN" "${EXTRA[@]}"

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

touch "$SRCFILE"
CRAB_LINKER=lld CRAB_LINK_ARGS="-Wl,--call-graph-ordering-file=$GRAPH" \
  cargo build --profile "$PROFILE" --bin "$BIN" "${EXTRA[@]}"
cp "$OUTDIR/$BIN" "$OUTDIR/$BIN-layout"
echo "layout: $OUTDIR/$BIN-layout" >&2

# Put the plain binary back under its usual name.
touch "$SRCFILE"
cargo build --profile "$PROFILE" --bin "$BIN" "${EXTRA[@]}"
