#!/bin/bash
# x68 (pre-registered 2026-12-23, before any game): the client's second round of fixes from the 2026-12-22 corpus, in one
# bundle: `-cf2` (wide attack and block lists), `-cr2` (the rule bits x67 keeps), `-pm3` (a near-tie with passing after
# combat goes to the cast), `-lp` / `-wp` (a pass of the second main phase plays the land / uses the idle planeswalker).
# FRA sealed, client pilot, client nets, paired, pinned search. Both seats play the base BASE: `ll-ms-do-ra-rg-cf-cr` if x66
# reads PROPOSE, none if it fails.
#   Twelve cells of 10 games x 12 decks (1,440 games), none of them x66's: 6805 6911 7013 | 7105 7211 7313 |
#   7515 7607 7703 | 7817 7901 8009. The rule is x66's: stop and fail after six cells if pooled < 47.0;
#   PROPOSE (the user decides) iff pooled >= 49.5 and no group of three < 46.0. "No loss" is the question; no extra seeds.
#   Plays after x66 and x63, never beside them.
# Amended 2026-12-23, still before any game: `-rw5` (the search picks replies to their plays) joins the bundle. Priced at every
#   recorded reply window it gains 3.77 +- 1.87 points a changed answer (ML_NOTES x69). Same cells, same rule.
# Amended again 2026-12-24 00:00 UTC, still before any game: `-rx` (the playouts cast tricks that do more than +X/+X) joins.
#   At the 926 recorded attacks and blocks with such a trick castable, +5.17 +- 3.28 points a changed answer (ML_NOTES x72).
# run.sh SEED...   prints one line a cell; a finished cell is not played again.
cd "$(dirname "$0")/../.."
export RUST_MIN_STACK=33554432 CRAB_SEALED_SET=fra CRAB_SEALED_DECKS=12 CRAB_POLICY_NET=nets/policy-champion.safetensors
export CRAB_NET=nets/fra-v9-s43.safetensors,nets/fra-v9-s97.safetensors,nets/fra-v9-s151.safetensors,nets/fra-v9-s199.safetensors
L=${LADDER:-.ladder/x68/bot_ladder}; B=mcts-net67-menu-mc-df-anm10-wd2-wl-hm1${BASE:+-$BASE}; E=nn-ks-hr-ho-hc-sv-rs-kx-fp-ea+evid
for s in "$@"; do
  f=.ladder/x68/fra-$s.txt
  [ -s "$f" ] || { "$L" --a $B-${NEW:-cf2-cr2-pm3-lp-wp-rw5-rx}-$E --b $B-$E --decks sealed --games 10 --seed "$s" --threads "${T:-4}" --pin-search > "$f.tmp" 2>&1 && mv "$f.tmp" "$f"; }
  echo "fra-$s $(grep -a -A1 "^paired" "$f" | tr '\n' ' ')"
done
