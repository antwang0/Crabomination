#!/usr/bin/env bash
# Two evaluation fields, identical generated player lists and eligible swaps.
set -euo pipefail
d=tournament_data/diagnostics/search/audit
mkdir -p "$d"
export CRAB_NET=nets/fra-v9-s43.safetensors RUST_MIN_STACK=268435456 CRAB_FRA_MIN_DECKS=8
unset CRAB_FRA_HAND_MODEL CRAB_FIELD_EXTRA CRAB_GAUNTLET_ROWS
names=$(python -c 'import json; print("|".join(c["name"] for c in json.JSONDecoder().raw_decode(open("tournament_data/fra_pool_report.html").read().split("const DATA = ")[1])[0]["cards"] if (c["types"]=="Instant" or "Creature" in c["types"]) and c["gih"] is not None))')
for seed in 3881 3911; do
 target/release-fast/fra_card_eval --set-played --field-mix sealed17 --field-pilot net67-evidence --matched-cost --out "$d/$seed" --only "$names" --sample-decks 960 --per-card 128 --pairs 1 --seed "$seed" --threads 20 --pilot net67-evidence > "$d/$seed.log" 2>&1
 tail -4 "$d/$seed.log"
done
