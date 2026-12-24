#!/bin/bash
# x66's cells with the rule of run.sh; finished cells are kept, so it can be started again at any time.
# One copy at a time (flock). Ends with "x66 ended" in out.txt.
# From cell 5 on, cells play side by side (a cell's last long game left three cores idle); the games, the
# order they are read in and the stop after six are the same.
cd "$(dirname "$0")/../.."; X=.ladder/x66; O=$X/out.txt
exec 9> $X/lock2; flock -n 9 || { echo "already running"; exit 0; }
FIRST="6501 6607 6701 6803 6907 7001"; REST="7103 7207 7309 7411 7507 7603"
read_out(){ : > $O; for s in "$@"; do [ -s $X/fra-$s.txt ] && $X/run.sh $s >> $O; done; }
play(){ s=$1; # a cell the old driver left playing is waited for, not played twice
  while pgrep -f "bot_ladder .*--seed $s " > /dev/null; do sleep 5; done; T=$2 $X/run.sh $s > /dev/null; }
export -f play; export X
echo $FIRST | xargs -n 1 | xargs -P 3 -I{} bash -c 'play {} 3' 9>&-
read_out $FIRST
if python3 $X/read.py stop; then
  echo $REST | xargs -n 1 | xargs -P 3 -I{} bash -c 'play {} 2' 9>&-
  read_out $FIRST $REST
fi
python3 $X/read.py final >> $O; echo "x66 ended $(date -u)" >> $O
