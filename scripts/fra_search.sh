#!/usr/bin/env bash
# Run from repo root with a release-fast fra_card_eval.
set -euo pipefail
d=tournament_data/diagnostics/search
r=tournament_data/fra_round2
bin=target/release-fast/fra_card_eval
export CRAB_NET=nets/fra-v9-s43.safetensors RUST_MIN_STACK=268435456 CRAB_FRA_MIN_DECKS=8
unset CRAB_FRA_HAND_MODEL CRAB_FIELD_EXTRA
mkdir -p "$d"
lists=("$r"/{me,ivan,ivan_ub}.txt tournament_data/diagnostics/instants/{blue,green}.txt)
play(){
 local out=$1 n=$2 seed=$3; shift 3
 export CRAB_GAUNTLET_ROWS="$d/$out.tsv"
 TIMEFORMAT='%3R'
 echo "$(date) $out"
 { time "$bin" --gauntlet "${lists[@]}" --field-pilot "${opponent:-net67-evidence}" --field-mix sealed17 --field "$n" --pairs 1 --threads 20 --seed "$seed" "$@" > "$d/$out.log" 2>&1; } 2>"$d/$out.seconds"
 test "$(wc -l < "$d/$out.tsv")" -eq "$((n+1))"
}
ply=(--pilot one-ply --ply-samples 3)
case "$1" in
 scale)
 play base 20 2371 --pilot net67-evidence
 for n in 1 3 5 9 16; do play "n$n" 20 2371 --pilot one-ply --ply-samples "$n"; done;;
 teach)
 play train 20 2903 "${ply[@]}" --adaptive --teacher "$d/train.jsonl"
 play test 20 2909 "${ply[@]}" --adaptive --teacher "$d/test.jsonl"
 OPENBLAS_NUM_THREADS=1 python scripts/fra_distill.py "$d";;
 costly)
 OPENBLAS_NUM_THREADS=1 python scripts/fra_distill.py "$d" --costly
 "$bin" --ply-puzzles --pilot one-ply --student "$d/costly.json" > "$d/puzzle-costly.tsv"
 play costly 20 2371 "${ply[@]}" --student "$d/costly.json";;
 pilots)
 play student 20 2371 "${ply[@]}" --student "$d/history.json"
 play belief 20 2371 "${ply[@]}" --adaptive --belief "$d/history.json"
 play tactical 20 2371 "${ply[@]}" --adaptive --tactical
 play adaptive 20 2371 --pilot one-ply --adaptive --ply-samples 5
 opponent=one-ply play duel 20 2971 --pilot one-ply --adaptive --ply-samples 5 --field-samples 3;;
 duel2)
 opponent=one-ply play duel2 20 2981 --pilot one-ply --adaptive --ply-samples 5 --field-samples 3
 opponent=one-ply play reverse2 20 2981 --pilot one-ply --adaptive --ply-samples 5 --field-samples 3 --reverse-pilots;;
 reverse)
 opponent=one-ply play reverse 20 2971 --pilot one-ply --adaptive --ply-samples 5 --field-samples 3 --reverse-pilots;;
 puzzles)
 for name in base three adaptive tactical belief student;do
  opts=("${ply[@]}")
  case $name in
   base) opts=(--pilot net67-evidence);;
   adaptive) opts=(--pilot one-ply --adaptive --ply-samples 5);;
   tactical) opts+=(--tactical);;
   belief|student) opts+=("--$name" "$d/history.json");;
  esac
  "$bin" --ply-puzzles "${opts[@]}" > "$d/puzzle-$name.tsv"
 done;;
 rate)
 names=$(python -c 'import json; print("|".join(c["name"] for c in json.JSONDecoder().raw_decode(open("tournament_data/fra_pool_report.html").read().split("const DATA = ")[1])[0]["cards"] if c["types"]=="Instant"))')
 for name in control search;do
  opts=(--pilot net67-evidence)
  if [[ $name == search ]];then opts=("${ply[@]}" --adaptive);fi
  "$bin" --set-played --field-mix sealed17 --field-pilot net67-evidence --matched-cost --out "$d/$name" --only "$names" --sample-decks 120 --per-card 16 --pairs 1 --seed 3137 --threads 20 "${opts[@]}" > "$d/$name.log" 2>&1
 done;;
 markets)
 python "$r/fra_auction.py" "$d/markets.tsv" --trials 1000 --seed 7713;;
 bundles)
 mapfile -t lists < <(find "$r/runs/decks" -regextype posix-extended -regex ".*/(me|ivan)_[0-9]+[.]txt" | sort)
 play bundles 20 3191 "${ply[@]}" --student "$d/history.json"
 python "$r/fra_report.py" "$d/markets.tsv" "$d/bundles.tsv" --output "$d/combinations.tsv" --forecast "$d/bids.tsv" > "$d/sheets.txt";;
 pool)
 lists=("$r"/{me,ivan,ivan_ub}.txt tournament_data/diagnostics/colours/all/{me_G_add1,ivan_B_add1,ivan_ub_G_add6}.txt "$r"/runs/decks/{me_31,me_62,me_15,ivan_127,ivan_63,ivan_125}.txt)
 play pool1 20 3221 "${ply[@]}" --adaptive
 play pool2 20 3223 "${ply[@]}" --adaptive;;
 *) echo "Choose scale, teach, costly, pilots, reverse, duel2, puzzles, rate, markets, bundles or pool";exit 1;;
esac
