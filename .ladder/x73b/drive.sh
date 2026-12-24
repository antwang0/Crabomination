#!/bin/bash
# x73b's cells with the rule of run.sh; finished cells are kept, so it can be started again at any time. One copy at a time
# (flock). With a pid as argument it waits for that run (x63b) to end first. Ends with "x73b ended" in out.txt.
cd "$(dirname "$0")/../.."; X=.ladder/x73b; O=$X/out.txt
exec 9> $X/lock; flock -n 9 || { echo "already running"; exit 0; }
[ -n "$1" ] && while kill -0 "$1" 2> /dev/null; do sleep 20; done
FIRST="7309 7331 7333"; REST="7349 7351 7369"
read_out(){ : > $O; for s in "$@"; do [ -s $X/fra-$s.txt ] && $X/run.sh $s >> $O; done; }
play(){ echo $1 | xargs -n 1 | xargs -P 3 -I{} env T=2 nice -n 5 $X/run.sh {} 9>&- > /dev/null; }
play "$FIRST"; read_out $FIRST
python3 $X/read.py stop && { play "$REST"; read_out $FIRST $REST; }
python3 $X/read.py final >> $O; echo "x73b ended $(date -u)" >> $O
