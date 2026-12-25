# Sourced by the sweep scripts. `undecided_by LINE NAME`: the count after NAME
# in bot_ladder's `undecided_by   cap N / board N / stuck N / draw N`, 0 when
# the line is empty. By name: the `board` column was added in front of `stuck`
# and `draw`, and a reader by position filed stuck games as legal draws.
undecided_by() {
  local n
  n=$(sed -n "s/.*[ \/]$2 \([0-9][0-9]*\).*/\1/p" <<<"$1")
  echo "${n:-0}"
}
