#!/usr/bin/env bash
# The FRA leaf's training recipe. The client's leaf is four seeds averaged.
#
#   scripts/train_fra_leaf.sh <out-dir> 43,97,151,199   # the standard: a set of nets
#   scripts/train_fra_leaf.sh <out-dir> <seed>          # one net
#
# A seed list (adopted 2026-12-22, the user's call; ML_NOTES x59b) trains one
# net per seed in one process, into <out-dir>/s<seed>/, on ONE stream of
# 125,000 games at 0.137 steps a game: the members share the games (the first
# seed's) and the teachers' scoring, and the unused deck net is skipped. Four
# nets passed the no-loss bar against four separate 62,500-game runs (pooled
# 50.45) at ~1.6x the speed. ⚠ Keep the games up: 62,500 shared games at
# 0.274 FAILED (x58, 48.75). ⚠ Read `loss_win` in stats.jsonl before a gate:
# above ~0.02 the net trained on raw results (x59).
# ⚠ For sets compared with each other. Against the client's leaf (250,000 games
# a net) a set trained this way missed the no-loss bar (x60, 49.35 vs 49.5):
# give nets meant for the client more games.
#
# One seed is the 2026-12-13 recipe (x41): 125,000 games at 0.274 steps a game.
#
# ST       the trainer: a release-fast `selfplay_train` built with
#          `--features cuda` (CUDARC_CUDA_VERSION=13000 on this box).
# TEACHERS the distillation teachers' safetensors, comma-separated (x36-x41:
#          the round-88 F nets, ENS4); hard-row weighting reads their spread.
# HOLDOUT  the holdout shard (x36-x41: .ladder/r88/fra_holdout.shard).
# GAMES    the game budget, default 125000. The cosine horizon is auto (steps
#          a game x games), so the anneal follows both.
# STEPS_PER_GAME, ACTORS   default 0.137 and 8 for a list, 0.274 and 4 for one.
set -eu
out=$1 seed=$2
: "${ST:?set ST to the cuda selfplay_train binary}"
: "${TEACHERS:?set TEACHERS to the teacher nets, comma-separated}"
: "${HOLDOUT:?set HOLDOUT to the holdout shard}"
mkdir -p "$out"
shared=() spg=0.274 actors=4
case $seed in *,*)
  # A trainer without the x59 fix can fall back to raw results unannounced.
  grep -qa actor_teach_wait_s "$ST" || { echo "$ST predates 2026-12-22's teacher fix (ML_NOTES x59); rebuild it" >&2; exit 1; }
  shared=(--member-seeds "$seed" --no-deck-net) spg=0.137 actors=8 seed=${seed%%,*} ;;
esac
CRAB_SEALED_SET=fra exec "$ST" --attn --lambda 0.7 --seed "$seed" --games "${GAMES:-125000}" --steps 200000 \
  --actors "${ACTORS:-$actors}" --window 500000 --lr 1e-4 --lr-cosine auto --relabel-mode new --stop-after-stale 12 \
  --sample-labelled --reset-unseen --holdout-file "$HOLDOUT" \
  --steps-per-game "${STEPS_PER_GAME:-$spg}" --actor-rated-decks --emb-init-std 0.05 --teacher "$TEACHERS" --teacher-alpha 0 --hard-beta 2 \
  "${shared[@]}" --out "$out"
