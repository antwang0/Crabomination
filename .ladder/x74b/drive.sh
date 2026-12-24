#!/bin/bash
# x74b's cells with the rule of run.sh; finished cells are kept, so it can be started again at any time. One copy at a time
# (flock). Waits until x73b has ended and ./pieces is written. Ends with "x74b ended" in out.txt.
cd "$(dirname "$0")/../.."; X=.ladder/x74b; O=$X/out.txt
exec 9> $X/lock; flock -n 9 || { echo "already running"; exit 0; }
until grep -q "x73b ended" .ladder/x73b/out.txt 2> /dev/null && [ -s $X/pieces ]; do sleep 20; done
FIRST="7411 7433 7451 7477 7481 7487"; REST="7499 7517 7523 7529 7537 7541"
read_out(){ : > $O; for s in "$@"; do [ -s $X/fra-$s.txt ] && $X/run.sh $s >> $O; done; }
play(){ echo $1 | xargs -n 1 | xargs -P 3 -I{} env T=2 nice -n 5 $X/run.sh {} 9>&- > /dev/null; }
play "$FIRST"; read_out $FIRST
python3 $X/read.py stop && { play "$REST"; read_out $FIRST $REST; }
python3 $X/read.py final >> $O; echo "x74b ended $(date -u)" >> $O
