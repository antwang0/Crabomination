#!/bin/bash
# x88b's cells with the rule of run.sh, four decks at a time; finished decks are kept, so it can be started again at any time. One copy
# at a time (flock). Ends with "x88b ended" in out.txt.
cd "$(dirname "$0")/../.."; X=.ladder/x88b; O=$X/out.txt
exec 9> $X/lock; flock -n 9 || { echo "already running"; exit 0; }
[ -s $X/pieces ] && [ -x $X/bot_ladder ] || { echo "no piece or no binary"; exit 1; }
FIRST="8011 8017 8039 8053 8069 8081"; REST="8087 8089 8093 8101 8111 8117"
read_out(){ : > $O; for s in "$@"; do $X/run.sh $s >> $O; done; }
play(){ for s in $1; do [ -s $X/fra-$s.txt ] || printf "$s/%s\n" {0..11}; done | xargs -r -P 4 -I{} nice -n 5 $X/run.sh {} 9>&- > /dev/null; }
play "$FIRST"; read_out $FIRST
python3 $X/read.py stop && { play "$REST"; read_out $FIRST $REST; }
python3 $X/read.py final >> $O; echo "x88b ended $(date -u)" >> $O
