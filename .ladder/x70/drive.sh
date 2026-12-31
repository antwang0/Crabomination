#!/bin/bash
# x70's rounds with the rule of run.sh, one pilot at a time on four threads; finished runs are kept, so it can be started again at any
# time. Ends with "x70 ended" in out.txt.
cd "$(dirname "$0")/../.."; X=.ladder/x70; O=$X/out.txt
exec 9> $X/lock; flock -n 9 || { echo "already running"; exit 0; }
for p in one-ply reserve client; do nice -n 5 $X/run.sh $p 40 7001 9>&-; done
python3 $X/read.py 40-7001 | tee $O
best=$(python3 $X/read.py 40-7001 | awk '/less the client/ { if (n == "" || $(NF-2) + 0 > d) { d = $(NF-2) + 0; n = $1 } } END { if (n != "" && d >= -3) print n }')
if [ -n "$best" ]; then
  echo "second round: $best" >> $O
  for p in "$best" client; do nice -n 5 $X/run.sh "$p" 120 7103 9>&-; done
  python3 $X/read.py 40-7001 120-7103 >> $O
else
  echo "more than 3 below the client: dropped" >> $O
fi
echo "x70 ended $(date -u)" >> $O
