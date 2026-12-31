#!/bin/bash
# x70 (pre-registered 2026-12-23, before any game): the one-ply search against the client's menu search. They share a net slot,
# so each plays the same five lists (corpus decks 0, 40, 80, 120, 160) against the same field (generated FRA sealed decks played
# by net67-evidence), same seeds, both seats. Both read the same four FRA nets.
#   client   the app's FRA pilot (256 playouts a move)
#   one-ply  every concrete menu move, three sampled worlds, the scored bot finishing the turn (docs/FRA_ONE_PLY.md)
#   reserve  one-ply with --reserve-main (cast now against holding an instant through the opponent's turn: list item 28)
# Screen: 40 opponents, seed 7001 (400 games a pilot, about +-6 points on a paired difference, the opponent as the unit).
# Rule: if the better one-ply is within 3 points of the client or above it, play that one and the client on 120 new opponents
# (seed 7103); one-ply's search is worth moving into the client if it is above there with the 95 % interval above 0. If it is
# more than 3 below, drop the idea. Adopts nothing by itself.
# Changed 2026-12-31, still before any game: `client` is the app's FRA pilot of today, after `origin`'s branches were merged: the check by
#   two kinds of player (x86) and the reply fixes (x74b), which were adopted apart and have not been matched together. What it was on 12-23
#   is `client-1223`, not played. Everything else stands: five lists, field, seeds, both rounds and the rule. Read with read.py.
# run.sh PILOT OPPONENTS SEED
cd "$(dirname "$0")/../.."
export RUST_MIN_STACK=268435456 CRAB_SEALED_SET=fra CRAB_POLICY_NET=nets/policy-champion.safetensors
export CRAB_NET=nets/fra-v9-s43.safetensors,nets/fra-v9-s97.safetensors,nets/fra-v9-s151.safetensors,nets/fra-v9-s199.safetensors
case $1 in
  client) p=(--pilot mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea-xs-pf-rw5-rx-cr2-cr3-wl-anm5-ar-vf32-vt4-vh6-vm-vg2-vn16+evid);;
  client-1223) p=(--pilot mcts-net67-menu-mc-df-anm10-wd2-wl-hm1-ll-ms-do-ra-rg-cf-cr-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea+evid);;
  one-ply) p=(--pilot one-ply --ply-samples 3 --adaptive);;
  reserve) p=(--pilot one-ply --ply-samples 3 --adaptive --reserve-main);;
  *) echo "client | client-1223 | one-ply | reserve"; exit 1;;
esac
o=.ladder/x70/$1-$2-$3; export CRAB_GAUNTLET_ROWS=$o.tsv
[ -s "$o.txt" ] || { time "${EVAL:-.ladder/x70/fra_card_eval}" --gauntlet .ladder/x70/deck*.txt "${p[@]}" --field-pilot net67-evidence \
  --field-mix sealed17 --field "$2" --pairs 1 --seed "$3" --threads "${T:-4}" > "$o.tmp" 2>&1 && mv "$o.tmp" "$o.txt"; }
tail -12 "$o.txt" | cut -c1-200
