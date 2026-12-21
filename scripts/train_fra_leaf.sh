#!/usr/bin/env bash
# The FRA leaf's training recipe, adopted 2026-12-13 (ML_NOTES x41: half the
# games is FREE, EVH vs EV9 49.4 / 50.1 pooled 49.75; the user's call). One
# net per call; the client's FRA leaf is four seeds averaged (43 97 151 199).
#
#   scripts/train_fra_leaf.sh <out-dir> <seed>
#
# ST       the trainer: a release-fast `selfplay_train` built with
#          `--features cuda` (CUDARC_CUDA_VERSION=13000 on this box).
# TEACHERS the distillation teachers' safetensors, comma-separated (x36-x41:
#          the round-88 F nets, ENS4); hard-row weighting reads their spread.
# HOLDOUT  the holdout shard (x36-x41: .ladder/r88/fra_holdout.shard).
# GAMES    the game budget, default 125000 (x57 measures 62500).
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
CRAB_SEALED_SET=fra exec "$ST" --attn --lambda 0.7 --seed "$seed" --games "${GAMES:-125000}" --steps 200000 \
  --actors 4 --window 500000 --lr 1e-4 --lr-cosine auto --relabel-mode new --stop-after-stale 12 \
  --sample-labelled --reset-unseen --holdout-file "$HOLDOUT" \
  --steps-per-game 0.274 --actor-rated-decks --emb-init-std 0.05 --teacher "$TEACHERS" --teacher-alpha 0 --hard-beta 2 \
  --out "$out"
