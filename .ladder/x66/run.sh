#!/bin/bash
# x66 (pre-registered 2026-12-23, before any game): the client's search fixes from the 2026-12-22 corpus, in one bundle.
# FRA sealed, client pilot, client nets: P + `-ll-ms-do-ra-rg-cf-cr` against P (P has `-wl-hm1`). Paired, pinned search.
# Four cells of 30 games x 12 decks (360 games each, 1,440 in all, about +-2 points pooled), seeds 6501 6607 6701 6803.
#   After two cells: stop and fail if pooled < 47.0.
#   PROPOSE (the user decides) iff pooled over the four >= 49.5 and no cell < 46.0. These are fixes of plain mistakes,
#   so the question is "no loss"; a gain under two points cannot be seen here and is not claimed. No extra seeds.
# Amended before any game: `-cr` is the seven rule bits of x65b (without `fairtrade`), and is in the bundle only if x65b
#   passes: CR= (empty) otherwise.
# Amended 2026-12-23 07:10 UTC, no game read (the machine stops when the session idles, and it took the first cell with it):
#   the same 1,440 games in twelve cells of 10 games x 12 decks, seeds 6501 6607 6701 | 6803 6907 7001 | 7103 7207 7309 |
#   7411 7507 7603. Stop and fail after six cells if pooled < 47.0. PROPOSE iff pooled >= 49.5 and none of the four groups
#   of three < 46.0.
# run.sh SEED...   prints one line a cell; a finished cell is not played again.
cd "$(dirname "$0")/../.."
export RUST_MIN_STACK=33554432 CRAB_SEALED_SET=fra CRAB_SEALED_DECKS=12 CRAB_POLICY_NET=nets/policy-champion.safetensors
export CRAB_NET=nets/fra-v9-s43.safetensors,nets/fra-v9-s97.safetensors,nets/fra-v9-s151.safetensors,nets/fra-v9-s199.safetensors
L=${LADDER:-.ladder/x66/bot_ladder}; B=mcts-net67-menu-mc-df-anm10-wd2-wl-hm1; E=nn-ks-hr-ho-hc-sv-rs-kx-fp-ea+evid
for s in "$@"; do
  f=.ladder/x66/fra-$s.txt
  [ -s "$f" ] || { "$L" --a $B-ll-ms-do-ra-rg-cf${CR--cr}-$E --b $B-$E --decks sealed --games 10 --seed "$s" --threads "${T:-4}" --pin-search > "$f.tmp" 2>&1 && mv "$f.tmp" "$f"; }
  echo "fra-$s $(grep -a -A1 "^paired" "$f" | tr '\n' ' ')"
done
