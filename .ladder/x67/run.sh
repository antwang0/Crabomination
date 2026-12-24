#!/bin/bash
# x67 (pre-registered 2026-12-23, before any game): the second round of rule fixes from the 2026-12-22 corpus
# (`bot::RF_RULE_FIXES_2`), scored bots, `fixes+rf:adopted,BITS` against `fra-fixes`, 125 games x 48 decks, paired.
#   Screen: each bit alone, FRA seeds 43 / 97. A bit whose two cells pool under 49.8 is left out.
#   Gate: the rest together on FRA seeds no x64 / x65 cell used, 137 / 149 / 163 / 173, cube 43, SOS 43.
#   KEEP iff every gate cell >= 49.8 and gate FRA pooled >= 50.0. One gate, no extra seeds, no second set.
#   Six bits are screened and the kept ones are chosen on it, so only the gate's cells count as evidence.
# run.sh BITS CELL...   (a cell is fra-43, sos-43, ...); prints one line a cell.
cd "$(dirname "$0")/../.."
export RUST_MIN_STACK=33554432 CRAB_SEALED_DECKS=48
L=${LADDER:-target/release-fast/bot_ladder}; b=$1; shift
for c in "$@"; do
  f=.ladder/x67/$b-$c.txt; d="--decks sealed --games 125"; e=
  case $c in fra-*) e="CRAB_SEALED_SET=fra";; cube-*) d="--decks cube --games 750";; esac
  [ -s "$f" ] || { env $e "$L" --a "fixes+rf:adopted,$b" --b fra-fixes $d --seed "${c#*-}" --threads "${T:-2}" > "$f.tmp" 2>&1 && mv "$f.tmp" "$f"; }
  echo "$b $c $(grep -a -i "paired" "$f" | tail -1)"
done
