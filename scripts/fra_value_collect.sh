#!/usr/bin/env bash
# Explicitly fix the same hand policy and concentration floor in every arm.
set -euo pipefail
out=${1:-tournament_data/diagnostics/value}
mkdir -p "$out"
export CRAB_FRA_MIN_DECKS=8
unset CRAB_FRA_HAND_MODEL CRAB_EVID_CAST CRAB_EVID_LAND CRAB_POSTERIOR_BANK CRAB_POSTERIOR_LAMBDA CRAB_POSTERIOR_BUILDERS
bin=target/release-fast/examples/fra_value
part() {
    local split=$1 builder=$2 start=$3 count=$4
    local path="$out/$split-$builder-$start"
    "$bin" "$builder" "$start" "$count" > "$path.rows" 2> "$path.log"
    test -s "$path.rows"
    grep -q 'posterior stats (.* 0, 0, 0)' "$path.log"
}
pids=()
for i in {0..3}; do
    part train native $((720000+i*4096)) 256 & pids+=("$!")
    part train rated $((820000+i*4096)) 256 & pids+=("$!")
    part client client $((1020000+i*1280)) 80 & pids+=("$!")
done
part valid native 920000 192 & pids+=("$!")
part valid rated 930000 192 & pids+=("$!")
part test native 950000 320 & pids+=("$!")
part test rated 970000 320 & pids+=("$!")
status=0
for pid in "${pids[@]}"; do wait "$pid" || status=1; done
if (( status )); then exit 1; fi
for split in train valid test client; do
    cat "$out/$split"-*.rows > "$out/$split.jsonl"
done
