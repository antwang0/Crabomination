#!/usr/bin/env bash
# The hidden-information model's ladder gate (2026-12-09, pre-registered
# before any cell ran). ML_NOTES "The hidden-information distribution model".
#
# QUESTION. Does the deck posterior with the hand evidence (`+evid`) make a
# better honest bot than the existing honest redeal? The census says its worlds
# are about 2x closer to the truth (hand_hit, seed 43: SOS .182 vs .092, FRA
# .170 vs .102, cube .096 vs .052, pod4 .120 vs .061). This asks whether that
# turns into wins. The round of 2026-11-19 found the table net's belief, 1.8x
# popularity's recall, did NOT.
#
# PILOT X = `mcts-net67-256`, the client's search on the SOS champion, and on
# `nets/fra-champion.safetensors` for FRA. Pods use `mcts-dflt-256` (the pod A/B
# takes no net leaf).
#
# CELLS (paired; seeds 4401 / 4503, which no earlier round read):
#   fair   X+evid vs X+pop   SOS, FRA (sealed 22 x 12; paired, so even), cube (32 x 8)
#   price  X+evid vs X       the same cells
#   pop    X+pop  vs X       the same cells: this tip's price of the popularity
#                            redeal, against the round of 2026-11-19's -0.25..-0.65
#   fair_client  X+evid vs X+pop on SOS and FRA with CRAB_SEALED_BUILDER=client
#          (decks from a builder the posterior's bank does not hold), seed
#          4401; recorded beside `fair`, not in its mean
#   pod    mcts-dflt-256+evid vs mcts-dflt-256, --commander --seats 4,
#          240 deals x 4 seats
#
# READINGS (on `fair`, mean over the 6 cells):
#   >= 50.75 and no cell < 48.5 -> propose `+evid` as the client's honest
#                                  redeal (a CRAB_HONEST-style toggle, off by
#                                  default; the user's call)
#   49.25 .. 50.75              -> equal; record. Popularity stays the
#                                  cheaper honest redeal.
#   < 49.25                     -> the posterior's worlds lose; record, close.
#   `price` and `pop` are recorded beside it (what honesty costs against a bot
#   that reads the list). `pod`: >= 1.03x its due share with the 95 % interval
#   above 1.00x -> the posterior beats the leaking default in pods; record.
#   Strength only: latency is read off the cells' wall clock, not gated here.
set -eu
cd "$(git rev-parse --show-toplevel)"
LADDER=${LADDER:-target/release/bot_ladder}
R=${R:-.ladder/hidden}
THREADS=${THREADS:-22}
mkdir -p "$R"
[ -x "$LADDER" ] || { echo "missing $LADDER (cargo build --release --bin bot_ladder)" >&2; exit 1; }

cell() { # out a b set seed  (set: sos | fra | cube)
  local f="$R/$1.txt"
  if [ -s "$f" ] && grep -q "A win%" "$f"; then return; fi
  case $4 in
    sos)  CRAB_NET=nets/champion.safetensors $LADDER --a "$2" --b "$3" --decks sealed --games 22 --seed "$5" --threads "$THREADS" > "$f" 2>&1 ;;
    fra)  CRAB_SEALED_SET=fra CRAB_NET=nets/fra-champion.safetensors $LADDER --a "$2" --b "$3" --decks sealed --games 22 --seed "$5" --threads "$THREADS" > "$f" 2>&1 ;;
    cube) CRAB_NET=nets/champion.safetensors $LADDER --a "$2" --b "$3" --decks cube --games 32 --seed "$5" --threads "$THREADS" > "$f" 2>&1 ;;
  esac
  echo "  $1: $(grep -E 'A win%' "$f" | tail -1 | tr -s ' ')"
}

X=mcts-net67-256
echo "=== hidden gate start $(date)"
for seed in 4401 4503; do for set in sos fra cube; do
  cell "fair_${set}_${seed}"  "$X+evid" "$X+pop" "$set" "$seed"
  cell "price_${set}_${seed}" "$X+evid" "$X"     "$set" "$seed"
  cell "pop_${set}_${seed}"   "$X+pop"  "$X"     "$set" "$seed"
done; done
# Out-of-bank decks: the client opponent's builder, which the posterior's
# heuristic + rated bank does not hold (a human's deck is built by none).
for set in sos fra; do
  CRAB_SEALED_BUILDER=client cell "fair_${set}_client_4401" "$X+evid" "$X+pop" "$set" 4401
done
f="$R/pod.txt"
if ! [ -s "$f" ]; then
  $LADDER --commander --seats 4 --games 240 --a mcts-dflt-256+evid --b mcts-dflt-256 --seed 4401 --threads "$THREADS" > "$f" 2>&1
fi
python3 - "$R" <<'PY' | tee "$R/summary.txt"
import re, sys, pathlib, statistics as st
R = pathlib.Path(sys.argv[1])
def read(n):
    m = re.findall(r"A win%\s+([0-9.]+)%", (R / f"{n}.txt").read_text()); return float(m[-1])
for kind in ("fair", "price", "pop"):
    v = {f"{s}_{g}": read(f"{kind}_{s}_{g}") for g in (4401, 4503) for s in ("sos", "fra", "cube")}
    print(f"{kind}: " + "  ".join(f"{k} {x:.1f}" for k, x in v.items()) + f"  mean {st.mean(v.values()):.2f}  min {min(v.values()):.1f}")
print("fair, client-built decks: " + "  ".join(f"{s} {read(f'fair_{s}_client_4401'):.1f}" for s in ("sos", "fra")))
fair = [read(f"fair_{s}_{g}") for g in (4401, 4503) for s in ("sos", "fra", "cube")]
m = st.mean(fair)
print("verdict:", "PROPOSE +evid as the client's honest redeal" if m >= 50.75 and min(fair) >= 48.5
      else "EQUAL; popularity stays the cheaper honest redeal" if m >= 49.25 else "LOSES; close")
PY
echo "pod: see $R/pod.txt"
echo "=== hidden gate done $(date)"
