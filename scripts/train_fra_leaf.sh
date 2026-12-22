#!/usr/bin/env bash
# The FRA leaf's training recipe, adopted 2026-12-13 (ML_NOTES x41: half the
# games is FREE, EVH vs EV9 49.4 / 50.1 pooled 49.75; the user's call). One
# net per call; the client's FRA leaf is four seeds averaged (43 97 151 199).
#
#   scripts/train_fra_leaf.sh <out-dir> <seed>
#   scripts/train_fra_leaf.sh <out-dir> 43,97,151,199   # x58: one shared actor stream
#
# A seed list trains one net per seed in one process, into <out-dir>/s<seed>/:
# the members share the games (the first seed's) and the teachers' scoring,
# GAMES is each member's budget, and the unused deck net is skipped. ⚠ Not the
# adopted recipe: 2x faster, but it FAILED x58's gate against four separate
# runs at 62,500 games (pooled 48.75, bar 49.5). With GAMES=125000
# STEPS_PER_GAME=0.137 ACTORS=8 it passed (x59b, 50.45), ~1.6x faster.
#
# ST       the trainer: a release-fast `selfplay_train` built with
#          `--features cuda` (CUDARC_CUDA_VERSION=13000 on this box).
# TEACHERS the distillation teachers' safetensors, comma-separated (x36-x41:
#          the round-88 F nets, ENS4); hard-row weighting reads their spread.
# HOLDOUT  the holdout shard (x36-x41: .ladder/r88/fra_holdout.shard).
# GAMES    the game budget, default 125000 (x57 measures 62500).
# STEPS_PER_GAME, ACTORS   default 0.274 and 4, the adopted recipe (x59 varies them).
#
# 125,000 games (was 250,000): the cosine horizon is auto (0.274 steps a
# game), so the anneal compresses with the budget. Four runs at once beat two
# (x20) when ~45 GB is free.
set -eu
out=$1 seed=$2
: "${ST:?set ST to the cuda selfplay_train binary}"
: "${TEACHERS:?set TEACHERS to the teacher nets, comma-separated}"
: "${HOLDOUT:?set HOLDOUT to the holdout shard}"
mkdir -p "$out"
shared=()
case $seed in *,*) shared=(--member-seeds "$seed" --no-deck-net); seed=${seed%%,*} ;; esac
CRAB_SEALED_SET=fra exec "$ST" --attn --lambda 0.7 --seed "$seed" --games "${GAMES:-125000}" --steps 200000 \
  --actors "${ACTORS:-4}" --window 500000 --lr 1e-4 --lr-cosine auto --relabel-mode new --stop-after-stale 12 \
  --sample-labelled --reset-unseen --holdout-file "$HOLDOUT" \
  --steps-per-game "${STEPS_PER_GAME:-0.274}" --actor-rated-decks --emb-init-std 0.05 --teacher "$TEACHERS" --teacher-alpha 0 --hard-beta 2 \
  "${shared[@]}" --out "$out"
