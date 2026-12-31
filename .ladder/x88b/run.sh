#!/bin/bash
# x88b (pre-registered 2026-12-31, before the pieces were priced and before any game; built and queued at the user's word): a cheaper
# double-check for the app's bot. `-vf16-vp` plays the search's pick and the rule bot's move out in 16 shared worlds with the scored bot
# in both seats, and that bot reads every simulated attack and block with all four FRA nets. The ends stay with the four nets.
#   `-v1`: the simulated lines are read by one of the four, another each world. `-v0`: by the material evaluation, no net.
# Which one plays: both are priced first (corpus_regret --a P-vX --b P --classes play --one-in 4, all 600 recorded games; the two asks share
#   their dice, so only the check's verdict differs; that is 19,108 spots, 9 hours, so the first 3,000 in the tool's random order, as in
#   x76: settled with no price read). The cheaper of the two in CPU whose mean loss a decision is under 0.02 points plays
#   the match (the whole check was worth +0.126 +- 0.082 there, x76). If neither is under it, no match.
# Added 2026-12-31, still before a price was read or a game played: `-vq`, the check stops after 4, 8 or 12 worlds once the answer is
#   clear (the gap is over two standard errors, or no world told the two moves apart). At 96 recorded checks that is 9.3 worlds of 16, no
#   check turned round, 5 small gaps (0.0001 a check, of a mean 0.037) read as none. It joins whichever reader plays, if 400 more recorded
#   positions keep its loss under 0.001 a check; without a reader it plays alone.
# FRA sealed, client nets, paired, pinned search. Twelve cells of 10 games x 12 decks (1,440 games), none played before:
#   8011 8017 8039 | 8053 8069 8081 | 8087 8089 8093 | 8101 8111 8117. Stop and fail after six cells if pooled < 47.0.
#   PROPOSE (the user decides) iff pooled >= 49.5 and no group of three < 46.0. "No loss" is the question: what it buys is time, not
#   games. No extra seeds, no second candidate on these. Never beside another match.
# run.sh SEED/DECK plays one deck of a cell into decks/ (one thread; `CRAB_LADDER_ONLY` keeps the field and the seeds, so a restart loses
#   minutes); run.sh SEED puts the twelve together and prints one line. NEW = the candidate, in ./pieces.
cd "$(dirname "$0")/../.."
export RUST_MIN_STACK=33554432 CRAB_SEALED_SET=fra CRAB_SEALED_DECKS=12 CRAB_POLICY_NET=nets/policy-champion.safetensors
export CRAB_NET=nets/fra-v9-s43.safetensors,nets/fra-v9-s97.safetensors,nets/fra-v9-s151.safetensors,nets/fra-v9-s199.safetensors
X=.ladder/x88b; L=${LADDER:-$X/bot_ladder}; E=+evid
P=mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea-xs-pf-rw5-rx-cr2-cr3-wl-anm5-ar-vf16-vp
NEW=$(cat $X/pieces) || exit 1
for s in "$@"; do
  if [[ $s == */* ]]; then
    d=$X/decks/${s/\//-}; [ -s "$d.jsonl" ] && continue
    rm -f "$d.tmp"
    CRAB_LADDER_ONLY=${s#*/} "$L" --a $P-$NEW$E --b $P$E --decks sealed --games 10 --seed "${s%/*}" --threads 1 --pin-search --ledger "$d.tmp" > "$d.txt" 2>&1
    [ "$(grep -c '"pair":' "$d.tmp")" = 5 ] && mv "$d.tmp" "$d.jsonl"; continue
  fi
  f=$X/fra-$s.txt
  [ -s "$f" ] || python3 $X/join.py "$s" "$f" || continue
  echo "fra-$s $(grep -a -A1 "^paired" "$f" | tr '\n' ' ')"
done
