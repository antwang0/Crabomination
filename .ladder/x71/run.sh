#!/bin/bash
# x71 (pre-registered 2026-12-23, before any game): choose the bot's sealed deck by playing (list item E44, `deck_race`).
# The builder's best eight builds of a pool race typical FRA sealed opponents with the fast scored bot (16, then 32, then 64
# opponents, seats swapped, half the builds dropped each time; the deck value counts as 40 games); the winner against the
# production builder's own pick from the same pool. FRA pools.
#   A  the scored bot in both seats, 16 pairs a pool, 240 pools, seed 7403: look once. "over every pool" lower 95 % bound
#      above 50 -> B. Otherwise it fails; no second setting is tried on these pools.
#   B  the client's pilot in both seats, 1 pair a pool, 600 pools, seed 7507: worth offering if "over every pool" >= 51.0.
# Offering it in the app is the user's call. run.sh A|B   (rows files resume after a restart)
cd "$(dirname "$0")/../.."
export RUST_MIN_STACK=33554432 CRAB_SEALED_SET=fra CRAB_POLICY_NET=nets/policy-champion.safetensors
export CRAB_NET=nets/fra-v9-s43.safetensors,nets/fra-v9-s97.safetensors,nets/fra-v9-s151.safetensors,nets/fra-v9-s199.safetensors
case $1 in
  A) p=(--pilot fra-fixes --pools 240 --pairs 16 --seed 7403);;
  B) p=(--pilot mcts-net67-menu-mc-df-anm10-wd2-wl-hm1-ll-ms-do-ra-rg-cf-cr-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea+evid --pools 600 --pairs 1 --seed 7507);;
  *) echo "A | B"; exit 1;;
esac
exec nice -n 5 "${EVAL:-.ladder/x71/fra_card_eval}" --ab --trial raced-vs-adopted "${p[@]}" --threads "${T:-4}" --skip-same \
  --rows .ladder/x71/rows$1.tsv --decks .ladder/x71/decks$1.jsonl > .ladder/x71/out$1.txt 2>&1
