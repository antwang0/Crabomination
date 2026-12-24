#!/bin/bash
# x63 (pre-registered 2026-12-23, before any game): the FRA deck value refitted to the client's pilot
# (scripts/deck_value_pilot.py on the 2026-12-22 corpus, colour+type, ridge 1000, half applied)
# against the compiled value, both seats the client's pilot, 2 games a pool, seed 7211.
# Read: "over every pool" (a pool both build alike counts 50).
#   Look 1 at 600 pools: under 50.5 -> stop, fails. Otherwise on to 1,250 pools.
#   Pass at 1,250: the pool-level 95 % lower bound is above 50.
# No early pass, no extra seeds. A restart resumes from rows.tsv.
cd "$(dirname "$0")/../.."
export RUST_MIN_STACK=33554432 CRAB_SEALED_SET=fra CRAB_DECK_VALUE=.ladder/x63/v_pilot.json
export CRAB_POLICY_NET=nets/policy-champion.safetensors
export CRAB_NET=nets/fra-v9-s43.safetensors,nets/fra-v9-s97.safetensors,nets/fra-v9-s151.safetensors,nets/fra-v9-s199.safetensors
exec nice -n 5 .ladder/x63/fra_card_eval --ab --trial value-vs-adopted --pilot mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea+evid \
  --pools ${1:-600} --pairs 1 --seed 7211 --threads 4 --skip-same --rows .ladder/x63/rows.tsv > .ladder/x63/out${1:-600}.txt 2>&1
