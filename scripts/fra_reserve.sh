#!/usr/bin/env bash
# Run from the repo root. Output is separate from the pre-fix archive.
set -euo pipefail
d=tournament_data/diagnostics/search/reserve
r=tournament_data/fra_round2
bin=target/release-fast/fra_card_eval
export CRAB_NET=nets/fra-v9-s43.safetensors RUST_MIN_STACK=268435456 CRAB_FRA_MIN_DECKS=8
unset CRAB_FRA_HAND_MODEL CRAB_FIELD_EXTRA CRAB_GAUNTLET_ROWS CRAB_DUMP_TRACES
mkdir -p "$d"
lists=("$r"/{me,ivan,ivan_ub}.txt tournament_data/diagnostics/instants/{blue,green}.txt)
pilot=(--pilot one-ply --ply-samples 3 --adaptive)
field=(--field-pilot net67-evidence --field-mix sealed17 --threads 20 --pairs 1)
play(){
 local arm=$1 seed=$2; shift 2
 CRAB_GAUNTLET_ROWS="$d/$arm.tsv" "$bin" --gauntlet "${lists[@]}" "${pilot[@]}" "${field[@]}" --seed "$seed" --field 20 "$@" > "$d/$arm.log" 2>&1
 test "$(wc -l < "$d/$arm.tsv")" -eq 21
}
case "${1:-}" in
 games)
 play menu 2371 --teacher "$d/test.jsonl"
 play reserve 2371 --reserve-main
 play train 2903 --teacher "$d/train.jsonl"
 OPENBLAS_NUM_THREADS=1 python scripts/fra_distill.py "$d"
 ;;
 traces)
 for arm in menu reserve; do
  extra=()
  if [[ $arm == reserve ]]; then extra+=(--reserve-main); fi
  folder="$d/traces-$arm"
  mkdir -p "$folder"
  if compgen -G "$folder/*.txt" >/dev/null; then echo "Already populated $folder" >&2; exit 1; fi
  CRAB_DUMP_TRACES="$folder" CRAB_TRACE_NAMES=1 "$bin" --gauntlet "${lists[3]}" "${field[@]}" --field 60 --seed 4001 "${pilot[@]}" "${extra[@]}" > "$d/traces-$arm.log" 2>&1
 done
 ;;
 puzzles)
 for arm in menu reserve; do
  extra=()
  if [[ $arm == reserve ]]; then extra+=(--reserve-main); fi
  "$bin" --ply-puzzles "${pilot[@]}" "${extra[@]}" > "$d/$arm-puzzles.tsv"
 done
 ;;
 control|menu|reserve)
 arm=$1
 if [[ $arm == control ]]; then pilot=(--pilot net67-evidence); fi
 extra=()
 if [[ $arm == reserve ]]; then extra+=(--reserve-main); fi
 names=$(python -c 'import json; print("|".join(c["name"] for c in json.JSONDecoder().raw_decode(open("tournament_data/fra_pool_report.html").read().split("const DATA = ")[1])[0]["cards"] if c["types"]=="Instant" and c["gih"] is not None))')
 "$bin" --set-played --matched-cost --out "$d/$arm" --only "$names" --sample-decks 7200 --per-card 64 --seed 3559 "${pilot[@]}" "${field[@]}" "${extra[@]}" > "$d/$arm-ratings.log" 2>&1
 test "$(wc -l < "$d/$arm/matched.tsv")" -eq 1473
 ;;
 *) echo "Select games, traces, puzzles, control, menu or reserve" >&2; exit 1;;
esac
