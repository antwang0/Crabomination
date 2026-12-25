#!/bin/bash
# x74b (pre-registered 2026-12-24 07:00 UTC, before any game and before any piece was priced on today's client; queued at the
# user's word): this branch's leftover fixes on top of the app's bot, in one bundle. It takes the place of x68b, whose base was the
# client before the merge.
# Pieces that may join: `-rw5` (the search picks replies to their plays), `-rx` (the playouts cast tricks that do more than +X/+X),
#   `-cr2` (the six rules that passed on the scored bot, x67b; two of them repeat a `-pf` fix), `-cr3` (short of lands, scry digs for one).
# Each is priced first by itself on today's client at the 600 recorded games' decisions (corpus_regret --a P+piece --b P): it joins
#   if its mean gain a changed answer is not below 0. Under 10 changed answers it joins as it is.
#   `-cr2` is priced on two samples (land drops, one in 2; all plays, one in 12): their sums are weighted by those rates.
# Left out from the start: `-pm3`, `-wp` (priced at nothing or less, x69b), `-cf3` (3 of 601 decisions), `-cf2`, `-lp` (a `-pf` fix does
#   the same), `-rk`, `-rt`, `-lh8` (they move every decision and cost time: x69b's screens).
# FRA sealed, client nets, paired, pinned search. Twelve cells of 10 games x 12 decks (1,440 games), none played before:
#   7411 7433 7451 | 7477 7481 7487 | 7499 7517 7523 | 7529 7537 7541. Stop and fail after six cells if pooled < 47.0.
#   PROPOSE (the user decides) iff pooled >= 49.5 and no group of three < 46.0. "No loss" is the question. No extra seeds.
#   Plays after x73b, never beside another match. The base stays the app's bot of today whatever x73b reads.
# run.sh SEED...   prints one line a cell; a finished cell is not played again. NEW = the pieces that joined, in ./pieces.
# `-pf` here is the binary of 2026-12-24 05:23 (.ladder/x73b/bot_ladder), eighteen fixes; a later build's `-pf` has the landcycler too.
cd "$(dirname "$0")/../.."
export RUST_MIN_STACK=33554432 CRAB_SEALED_SET=fra CRAB_SEALED_DECKS=12 CRAB_POLICY_NET=nets/policy-champion.safetensors
export CRAB_NET=nets/fra-v9-s43.safetensors,nets/fra-v9-s97.safetensors,nets/fra-v9-s151.safetensors,nets/fra-v9-s199.safetensors
L=${LADDER:-.ladder/x73b/bot_ladder}; P=mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea-xs-pf; E=wl-anm5-ar+evid
NEW=$(cat .ladder/x74b/pieces) || exit 1
# Since 2026-12-25 05:40 UTC (the container restarted twice in two hours, and a cell takes four) an unfinished cell is played one deck at
#   a time: `CRAB_LADDER_ONLY` keeps the field, the deck's index and its seeds, so the games are the same ones. `run.sh SEED/DECK` plays
#   one deck into decks/; `run.sh SEED` puts the twelve together. Cells, order of the groups and the rule are as registered.
play(){ "$L" --a $P-$NEW-$E --b $P-$E --decks sealed --games 10 --seed "$1" --threads "$2" --pin-search "${@:3}"; }
for s in "$@"; do
  if [[ $s == */* ]]; then
    d=.ladder/x74b/decks/${s/\//-}; [ -s "$d.jsonl" ] && continue
    rm -f "$d.tmp"; CRAB_LADDER_ONLY=${s#*/} play "${s%/*}" 1 --ledger "$d.tmp" > "$d.txt" 2>&1
    [ "$(grep -c '"pair":' "$d.tmp")" = 5 ] && mv "$d.tmp" "$d.jsonl"; continue
  fi
  f=.ladder/x74b/fra-$s.txt
  [ -s "$f" ] || python3 .ladder/x74b/join.py "$s" "$f" || continue
  echo "fra-$s $(grep -a -A1 "^paired" "$f" | tr '\n' ' ')"
done
