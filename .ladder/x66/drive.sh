#!/bin/bash
# x66's cells in order with the rule of run.sh; finished cells are kept, so it can be started again at any time.
# One copy at a time (flock). Ends with "x66 ended" in out.txt.
cd "$(dirname "$0")/../.."; O=.ladder/x66/out.txt
exec 9> .ladder/x66/lock; flock -n 9 || { echo "already running"; exit 0; }
: > $O; n=0
for s in 6501 6607 6701 6803 6907 7001 7103 7207 7309 7411 7507 7603; do
  .ladder/x66/run.sh $s >> $O; n=$((n+1))
  [ $n = 6 ] && { python3 .ladder/x66/read.py stop || break; }
done
python3 .ladder/x66/read.py final >> $O; echo "x66 ended $(date -u)" >> $O
