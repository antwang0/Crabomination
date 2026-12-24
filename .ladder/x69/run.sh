#!/bin/bash
# x69 (pre-registered 2026-12-23, before any game): cheap screens for the third round of client fixes, at 64 rollouts a move
# in both seats (a quarter of the client's, so four times the games for the time). FRA sealed, client nets, paired, pinned.
#   NEW=rk-rt  the playouts' bot casts its best card and keeps flash creatures for the other player's turn
#   NEW=lh8    from turn 14 on, playouts run eight turns instead of three
#   NEW=rx     the playouts cast tricks that do more than +X/+X (registered 2026-12-23 23:46 UTC, before any game; +1 % time)
#              Not to be played: its price cleared the bar at 926 recorded spots, so it is in x68's bundle.
#   NEW=rh     the scored bot plays the playouts (same time; 2.8 times the CPU a rollout, so it has to win clearly at equal rollouts)
# Each against the client's FRA pilot at 64 rollouts, twelve cells of 10 games x 12 decks (1,440 games, about +-2 points):
#   rk-rt 6904 7010 7112 7214 7316 7402 7518 7624 7720 7826 7912 8018 | lh8, rx and rh the same seeds. rh needs pooled >= 52.0.
# Rule: stop after six cells if pooled < 48.0. After twelve, a variant goes on to a gate at the client's 256 rollouts only if
# pooled >= 50.5 with no group of three cells < 46.0; otherwise it is dropped. A screen adopts nothing. No extra seeds.
# NEW=... run.sh SEED...   prints one line a cell; a finished cell is not played again.
cd "$(dirname "$0")/../.."
export RUST_MIN_STACK=33554432 CRAB_SEALED_SET=fra CRAB_SEALED_DECKS=12 CRAB_POLICY_NET=nets/policy-champion.safetensors
export CRAB_NET=nets/fra-v9-s43.safetensors,nets/fra-v9-s97.safetensors,nets/fra-v9-s151.safetensors,nets/fra-v9-s199.safetensors
L=${LADDER:-.ladder/x69/bot_ladder}; B=mcts-net67-menu-mc-df-anm10-wd2-wl-hm1-ll-ms-do-ra-rg-cf-cr; E=it64-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea+evid
for s in "$@"; do
  f=.ladder/x69/${NEW:?the switches to screen}-$s.txt
  [ -s "$f" ] || { "$L" --a $B-$NEW-$E --b $B-$E --decks sealed --games 10 --seed "$s" --threads "${T:-4}" --pin-search > "$f.tmp" 2>&1 && mv "$f.tmp" "$f"; }
  echo "$NEW-$s $(grep -a -A1 "^paired" "$f" | tr '\n' ' ')"
done
