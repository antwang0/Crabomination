#!/bin/bash
# x69b, the playouts' bot (`-rk-rt`, list items 28 and 32), re-registered 2027-01-01 before any game, at the user's word. In the app's search
# a move is weighed by short playouts whose bot casts a random castable card. `-rk`: its best-ranked card; `-rt`: flash creatures and
# attack-window instants wait for the other player's turn. The double-check's own players are not touched.
# What changed from 2026-12-23 (that version is in git; it had no games): the other side is today's app pilot, with the check by two kinds of
#   player and the reply fixes; and it is one match at the app's 256 playouts instead of a screen at 64 and then a gate, because the
#   check now costs about as much as the whole search, so a screen at 64 would save little. `-lh8` and `-rh` are not played here.
# FRA sealed, client nets, paired, pinned search. Twelve cells of 10 games x 12 decks (1,440 games), the seeds registered then, never played:
#   6904 7010 7112 | 7214 7316 7402 | 7518 7624 7720 | 7826 7912 8018.
# Rule: stop and fail after six cells if pooled < 49.0. After twelve, PROPOSE (the user decides) iff the pooled 95 % interval is wholly above
#   50 and no group of three cells < 46.0. It costs about a third more CPU in the search part of a move, so an even result is a loss.
#   No extra seeds, no second candidate on these. Never beside another match.
# run.sh SEED/DECK plays one deck of a cell into decks/ (one thread; `CRAB_LADDER_ONLY` keeps the field and the seeds, so a restart loses
#   minutes); run.sh SEED puts the twelve together and prints one line.
cd "$(dirname "$0")/../.."
export RUST_MIN_STACK=33554432 CRAB_SEALED_SET=fra CRAB_SEALED_DECKS=12 CRAB_POLICY_NET=nets/policy-champion.safetensors
export CRAB_NET=nets/fra-v9-s43.safetensors,nets/fra-v9-s97.safetensors,nets/fra-v9-s151.safetensors,nets/fra-v9-s199.safetensors
X=.ladder/x69; L=${LADDER:-$X/bot_ladder}; E=+evid
P=mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea-xs-pf-rw5-rx-cr2-cr3-wl-anm5-ar-vf32-vt4-vh6-vm-vg2-vn16
NEW=rk-rt
mkdir -p $X/decks
for s in "$@"; do
  if [[ $s == */* ]]; then
    d=$X/decks/${s/\//-}; [ -s "$d.jsonl" ] && continue
    rm -f "$d.tmp"
    CRAB_LADDER_ONLY=${s#*/} "$L" --a $P-$NEW$E --b $P$E --decks sealed --games 10 --seed "${s%/*}" --threads 1 --pin-search --ledger "$d.tmp" > "$d.txt" 2>&1
    # A finished run prints its pair count. A pair with a drawn game has no result and is left out, as in the ladder's own paired line.
    [ "$(grep -c '"pair":' "$d.tmp")" = "$(sed -n 's/^paired: \([0-9]*\) pairs.*/\1/p' "$d.txt")" ] && mv "$d.tmp" "$d.jsonl"; continue
  fi
  f=$X/fra-$s.txt
  [ -s "$f" ] || python3 $X/join.py "$s" "$f" || continue
  echo "fra-$s $(grep -a -A1 "^paired" "$f" | tr '\n' ' ')"
done
