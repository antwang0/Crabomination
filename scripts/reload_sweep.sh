#!/usr/bin/env bash
# State-reload sweep: random pods under `CRAB_POD_RELOAD` (pod/reload.rs), the
# differences grouped by JSON path.
#   scripts/reload_sweep.sh BIN SEED [GAMES=6] [STRIDE=40] [SECS=60]
# Seat counts 3-6 run side by side; a block stops at SECS. Every line needs a
# read: a path is where the reloaded copy first showed it, not the field lost.
# Exits 1 when there are any.
set -u
bin=$1 seed=$2 games=${3:-6} stride=${4:-40} secs=${5:-60}
out=$(mktemp -d)
for seats in 3 4 5 6; do
  CRAB_POD_RELOAD=$stride timeout "$secs" "$bin" --commander --pod-random --seats $seats \
    --games "$games" --seed "$seed" --threads 1 >"$out/$seats.log" 2>&1 &
done
wait
grep -h '^RELOAD\|panicked' "$out"/*.log >"$out/all" || true
echo "lines: $(wc -l <"$out/all") (logs in $out)"
sed -E 's/^.*\}: |^RELOAD seed.*: ([.a-z])/\1/; s/\[[0-9]+\]/[]/g; s/[0-9]+/N/g' "$out/all" | cut -c1-160 | sort | uniq -c | sort -rn | head -40
grep -h 'decided' "$out"/*.log | head
[ ! -s "$out/all" ]
