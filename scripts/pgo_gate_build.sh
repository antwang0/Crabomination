#!/usr/bin/env bash
# A gate binary: PGO trained on a search pilot, then the `(-382)` link order
# from a call graph profiled on the PGO binary itself. PERF `(-383)`: 2.08x
# games/s over plain release-fast at 23 threads, -42..-46 % cycles on pilot
# cells, outcome tables identical. **Opt-in**; never a PERF baseline.
#
#   scripts/pgo_gate_build.sh .ladder/x57          # writes .ladder/x57/bot_ladder
#   PILOT=mcts-... CRAB_NET=... scripts/pgo_gate_build.sh DIR
#
# Before trusting it for a gate, run one pre-registered cell on it and on a
# plain `target/release-fast/bot_ladder` and diff the reports (timings aside).
# Train seed 101 is outside every gate seed; keep it so. Builds in its own
# target dir (`PGO_TARGET`, default ~/crab-pgo-target: a cold release-fast
# build, ~12 min end to end on the 7900X3D, ~10 GB) and leaves the profile
# and graph in DIR. Never pass `-p` to either step (PERF `(-383)`'s trap).
set -euo pipefail
OUT=$(realpath -m "${1:?usage: pgo_gate_build.sh OUTDIR}")
R=$(cd "$(dirname "$0")/.." && pwd)
cd "$R"
mkdir -p "$OUT"
export CARGO_TARGET_DIR=${PGO_TARGET:-$HOME/crab-pgo-target}
export PGO_DIR=$OUT/pgo
PILOT=${PILOT:-mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx-it64}
NET=${CRAB_NET:-$R/nets/champion.safetensors}
POL=${CRAB_POLICY_NET:-$R/nets/policy-champion.safetensors}
export PGO_TRAIN="
export CRAB_NET=$NET CRAB_POLICY_NET=$POL
CRAB_SEALED_SET=fra \$PGO_BIN --a $PILOT --b gang --decks sealed --games 4 --threads 4 --seed 101 --pin-search >/dev/null
CRAB_SEALED_SET=sos \$PGO_BIN --a $PILOT --b gang --decks sealed --games 4 --threads 4 --seed 101 --pin-search >/dev/null
\$PGO_BIN --a gang --b gang --games 40 --decks cube --threads 4 --seed 101 >/dev/null
\$PGO_BIN --a gang --b gang --games 100 --decks fixed --threads 4 --seed 101 >/dev/null
"
PGO_PROFILE=release-fast scripts/pgo_build.sh bot_ladder

B=$CARGO_TARGET_DIR/release-fast/bot_ladder
echo "== call graph of the PGO binary"
valgrind --tool=callgrind --demangle=no --callgrind-out-file="$OUT/cg.f" "$B" --bench --threads 1 >/dev/null 2>&1 &
valgrind --tool=callgrind --demangle=no --callgrind-out-file="$OUT/cg.c" "$B" --a gang --b gang --decks cube --games 6 --threads 1 --seed 101 >/dev/null 2>&1 &
CRAB_SEALED_SET=fra valgrind --tool=callgrind --demangle=no --callgrind-out-file="$OUT/cg.s" "$B" --a gang --b gang --decks sealed --games 6 --threads 1 --seed 101 >/dev/null 2>&1 &
wait
LAYOUT_KEEP=0.995 python3 scripts/layout_profile.py "$OUT/callgraph.txt" "$OUT/cg.f" "$OUT/cg.c" "$OUT/cg.s"
rm -f "$OUT"/cg.?

echo "== link order"
RUSTFLAGS="-Cprofile-use=$PGO_DIR.profdata" CARGO_INCREMENTAL=0 LAYOUT_GRAPH=$OUT/callgraph.txt \
  scripts/layout_build.sh bot_ladder release-fast
cp "$B-layout" "$OUT/bot_ladder"
echo "== $OUT/bot_ladder (PGO + order); diff one cell against plain before a gate"
