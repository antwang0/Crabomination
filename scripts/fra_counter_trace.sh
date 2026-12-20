#!/usr/bin/env bash
set -euo pipefail
d=tournament_data/diagnostics/search/audit
mkdir -p "$d"
export CRAB_NET=nets/fra-v9-s43.safetensors RUST_MIN_STACK=268435456 CRAB_FRA_MIN_DECKS=8 CRAB_TRACE_NAMES=1
unset CRAB_FRA_HAND_MODEL CRAB_FIELD_EXTRA CRAB_GAUNTLET_ROWS
for pilot in net67-evidence one-ply; do
 export CRAB_DUMP_TRACES="$d/$pilot"
 mkdir -p "$CRAB_DUMP_TRACES"
 if compgen -G "$CRAB_DUMP_TRACES/*.txt" >/dev/null; then echo "Trace directory already populated"; exit 1; fi
 target/release-fast/fra_card_eval --gauntlet tournament_data/diagnostics/instants/blue.txt --field-mix sealed17 --field-pilot net67-evidence --field 60 --pairs 1 --seed 4001 --threads 20 --pilot "$pilot" --ply-samples 3 --adaptive > "$d/$pilot.log" 2>&1
done
