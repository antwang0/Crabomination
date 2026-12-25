#!/bin/bash
# x74b's cells with the rule of run.sh; finished cells and decks are kept, so it can be started again at any time. One copy at a time
# (flock). Waits until x73b has ended and ./pieces is written. Ends with "x74b ended" in out.txt.
cd "$(dirname "$0")/../.."; X=.ladder/x74b; O=$X/out.txt
exec 9> $X/lock; flock -n 9 || { echo "already running"; exit 0; }
until grep -q "x73b ended" .ladder/x73b/out.txt 2> /dev/null && [ -s $X/pieces ]; do sleep 20; done
FIRST="7411 7433 7451 7477 7481 7487"; REST="7499 7517 7523 7529 7537 7541"
read_out(){ : > $O; for s in "$@"; do $X/run.sh $s >> $O; done; }
# 7411/6 is played again as a check: that deck read 8-2 when its cell was played whole.
play(){ { [ "$1" = "$REST" ] && echo 7411/6; for s in $1; do [ -s $X/fra-$s.txt ] || printf "$s/%s\n" {0..11}; done; } | xargs -r -P 4 -I{} nice -n 5 $X/run.sh {} 9>&- > /dev/null; }
play "$FIRST"; read_out $FIRST
python3 $X/read.py stop && { play "$REST"; read_out $FIRST $REST; }
python3 $X/read.py final >> $O; echo "x74b ended $(date -u)" >> $O
