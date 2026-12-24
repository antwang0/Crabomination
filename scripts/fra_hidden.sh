#!/usr/bin/env bash
# Reproduce the prediction experiment from the repository root.
set -euo pipefail
out=${1:-tournament_data/diagnostics/hidden}
mkdir -p "$out"
bin=target/release-fast/examples/fra_hidden
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1
unset CRAB_FRA_HAND_MODEL CRAB_FRA_MIN_DECKS CRAB_EVID_CAST CRAB_EVID_LAND
unset CRAB_POSTERIOR_BANK CRAB_POSTERIOR_BUILDERS CRAB_POSTERIOR_LAMBDA
"$bin" train native 320000 240 1 > "$out/native-train.jsonl" 2> "$out/native-train.log" &
a=$!
"$bin" train rated 420000 240 1 > "$out/rated-train.jsonl" 2> "$out/rated-train.log" &
b=$!
wait "$a"
wait "$b"
cat "$out"/{native,rated}-train.jsonl > "$out/train.jsonl"
python scripts/fra_hidden.py train "$out" | tee "$out/train.log"
run_field() {
    local field=$1 seed=$2 model=$3 method=evidence
    case "$model" in
        posterior) method=posterior ;;
        board|learned) export CRAB_FRA_HAND_MODEL="$out/$model.json" ;;
        tempered) export CRAB_FRA_HAND_MODEL="$out/learned.json" CRAB_FRA_MIN_DECKS=8 ;;
        floor) export CRAB_FRA_MIN_DECKS=8 ;;
    esac
    "$bin" "$method" "$field" "$seed" 80 32 > "$out/$field-$model.jsonl" 2> "$out/$field-$model.log"
}
pids=()
for model in evidence posterior board learned tempered floor; do
    run_field native 520000 "$model" &
    pids+=("$!")
    run_field client 620000 "$model" &
    pids+=("$!")
done
status=0
for pid in "${pids[@]}"; do wait "$pid" || status=1; done
if (( status )); then exit 1; fi
python scripts/fra_hidden.py score "$out" | tee "$out/summary.log"
