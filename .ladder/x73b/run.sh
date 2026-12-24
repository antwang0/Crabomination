#!/bin/bash
# x73b (pre-registered 2026-12-24, before any game): `play_fixes::KEEP_CYCLER` for the client, the search's menu never landcycles
# a card its lands pay for (docs/AI_IMPROVEMENTS.md row 52). FRA sealed, client nets, paired, pinned search: until the switch
# changes a menu both seats play the same game, so a cell is much quieter than its pair count says.
#   A = the client's pilot + the switch (`-pf524287`), B = the client's pilot (`-pf`).
#   Six cells of 10 games x 12 decks (720 games): 7309 7331 7333 | 7349 7351 7369. Stop and fail after three if pooled < 48.0.
#   PROPOSE (the user decides) iff pooled >= 49.5 and no cell < 47.0. "No loss" is the question: the gain expected is about 0.3
#   points a game or less, which no match of this size can show. The gain's evidence is the recorded spots (ML_NOTES x73b).
#   No extra seeds. Plays after x63b, never beside it.
# run.sh SEED...   prints one line a cell; a finished cell is not played again.
# `-pf` here is the binary of 2026-12-24 05:23 (.ladder/x73b/bot_ladder), eighteen fixes; a later build's `-pf` has the landcycler too.
cd "$(dirname "$0")/../.."
export RUST_MIN_STACK=33554432 CRAB_SEALED_SET=fra CRAB_SEALED_DECKS=12 CRAB_POLICY_NET=nets/policy-champion.safetensors
export CRAB_NET=nets/fra-v9-s43.safetensors,nets/fra-v9-s97.safetensors,nets/fra-v9-s151.safetensors,nets/fra-v9-s199.safetensors
L=${LADDER:-.ladder/x73b/bot_ladder}; P=mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea-xs; E=wl-anm5-ar+evid
for s in "$@"; do
  f=.ladder/x73b/fra-$s.txt
  [ -s "$f" ] || { "$L" --a $P-pf524287-$E --b $P-pf-$E --decks sealed --games 10 --seed "$s" --threads "${T:-4}" --pin-search > "$f.tmp" 2>&1 && mv "$f.tmp" "$f"; }
  echo "fra-$s $(grep -a -A1 "^paired" "$f" | tr '\n' ' ')"
done
