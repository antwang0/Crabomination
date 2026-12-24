#!/bin/bash
# x64 (pre-registered 2026-12-23, before any game): the land picker judges "enters tapped unless ..." on the board
# (rating-fix bit `entry`). Scored bots, `fixes+rf:adopted,entry` against `fra-fixes`, 125 games x 48 decks, paired:
# FRA seeds 43 / 97 / 11 / 29, SOS and cube 43 / 97 -- the x6 bot-fix batch's form and bar.
#   KEEP iff every cell >= 49.8 and FRA pooled >= 50.0. No extra seeds.
# run.sh CELL...   (a cell is fra-43, sos-97, ...); prints one line a cell.
cd "$(dirname "$0")/../.."
export RUST_MIN_STACK=33554432 CRAB_SEALED_DECKS=48
L=${LADDER:-target/release-fast/bot_ladder}
# Amended before any game: SOS runs one cell (one conditional land in the set, so 97 repeats 43), cube two.
for c in "$@"; do
  f=.ladder/x64/$c.txt; d="--decks sealed --games 125"; e=
  case $c in fra-*) e="CRAB_SEALED_SET=fra";; cube-*) d="--decks cube --games 750";; esac
  [ -s "$f" ] || { env $e "$L" --a fixes+rf:adopted,entry --b fra-fixes $d --seed "${c#*-}" --threads "${T:-2}" > "$f.tmp" 2>&1 && mv "$f.tmp" "$f"; }
  echo "$c $(grep -a -i "paired" "$f" | tail -1)"
done
