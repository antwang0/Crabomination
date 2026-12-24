#!/bin/bash
# x65 (pre-registered 2026-12-23, before any game): the eight rule fixes from the 2026-12-22 corpus
# (`bot::RF_RULE_FIXES`), scored bots, `fixes+rf:adopted,BITS` against `fra-fixes`, 125 games x 48 decks, paired.
#   Screen: each bit alone, FRA seeds 43 / 97. A bit pooled under 49.7 is left out.
#   Gate: the rest together on fresh FRA seeds 11 / 29 / 53 / 61, cube 43 / 97, SOS 43.
#   KEEP iff every gate cell >= 49.8 and gate FRA pooled >= 50.0. No extra seeds.
# RESULT of the gate: FAIL (FRA 50.17 / 50.34 / 49.70 / 49.63, pooled 49.96). The eight are not adopted.
# x65b (registered after that read, before any of its games; a second try, to be reported as one): the seven without
#   `fairtrade`, the bit that read below even alone (49.87), on fresh FRA seeds 71 / 83 / 113 / 127, cube 43, SOS 43.
#   KEEP iff every cell >= 49.8 and FRA pooled >= 50.0. There is no third try.
# RESULT of x65b: PASS (FRA 49.90 / 50.18 / 50.05 / 49.98, pooled 50.03; cube 50.07, SOS 50.03): no loss, no gain to see.
# run.sh BITS CELL...   (a cell is fra-43, sos-43, ...); prints one line a cell.
cd "$(dirname "$0")/../.."
export RUST_MIN_STACK=33554432 CRAB_SEALED_DECKS=48
L=${LADDER:-target/release-fast/bot_ladder}; b=$1; shift
for c in "$@"; do
  f=.ladder/x65/$b-$c.txt; d="--decks sealed --games 125"; e=
  case $c in fra-*) e="CRAB_SEALED_SET=fra";; cube-*) d="--decks cube --games 750";; esac
  [ -s "$f" ] || { env $e "$L" --a "fixes+rf:adopted,$b" --b fra-fixes $d --seed "${c#*-}" --threads "${T:-2}" > "$f.tmp" 2>&1 && mv "$f.tmp" "$f"; }
  echo "$b $c $(grep -a -i "paired" "$f" | tail -1)"
done
