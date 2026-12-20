#!/usr/bin/env bash
# Independent field and draws. The deck generator reuses earlier lists.
set -euo pipefail
d=tournament_data/diagnostics/search
export CRAB_NET=nets/fra-v9-s43.safetensors RUST_MIN_STACK=268435456 CRAB_FRA_MIN_DECKS=8
unset CRAB_FRA_HAND_MODEL CRAB_FIELD_EXTRA
names=$(python -c 'import json; print("|".join(c["name"] for c in json.JSONDecoder().raw_decode(open("tournament_data/fra_pool_report.html").read().split("const DATA = ")[1])[0]["cards"] if c["types"]=="Instant" and c["gih"] is not None))')
for arm in control search;do
 opts=(--pilot net67-evidence)
 if [[ $arm == search ]]; then opts=(--pilot one-ply --ply-samples 3 --adaptive);fi
 target/release-fast/fra_card_eval --set-played --field-mix sealed17 --field-pilot net67-evidence --matched-cost --out "$d/$arm-repeat" --only "$names" --sample-decks 160 --per-card 32 --pairs 1 --seed 3559 --threads 20 "${opts[@]}" > "$d/$arm-repeat.log" 2>&1
done
