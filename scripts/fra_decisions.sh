#!/usr/bin/env bash
# Usage: bash scripts/fra_decisions.sh /tmp/fra-run [land|yard|mill ...]
set -eu
out=${1:?choose a fresh directory for raw traces}
shift
if [[ $# == 0 ]]; then set -- land yard mill; fi
d=tournament_data/diagnostics/colours
export CRAB_NET=nets/fra-v9-s43.safetensors RUST_MIN_STACK=268435456
export CRAB_TRACE_NAMES=1 CRAB_GY_AUDIT=1 CRAB_DECISION_FEATURES=1
for category in "$@"; do
  case $category in
    land) decks="me ivan ivan_ub wb_fixed ub_fixed wb_splash ub_splash ivan_ub_G_add6";;
    yard|mill) decks="me ivan_ub";;
    *) echo "Unknown category $category" >&2; exit 1;;
  esac
  for name in $decks; do
    case $name in
      me|ivan|ivan_ub) deck=tournament_data/fra_round2/$name.txt;;
      ivan_ub_G_add6) deck=$d/all/$name.txt;;
      *) deck=$d/$name.txt;;
    esac
    for split in train valid; do
      seed=1021 field=32 pairs=1 samples=12
      if [[ $split == valid ]]; then seed=1031 field=12; fi
      if [[ $category != land ]]; then
        field=48
        if [[ $split == valid ]]; then field=16; fi
        pairs=2
      fi
      if [[ $category == mill ]]; then
        samples=32
        if [[ $split == train ]]; then seed=612 field=150; else seed=1049 field=512; fi
      fi
      dir=$out/$category/$split/$name
      mkdir -p "$(dirname "$dir")"
      mkdir "$dir"
      for mode in original replay; do
        unset CRAB_GY_BRANCHES CRAB_LAND_AUDIT CRAB_GY_THEORIX_MAX
        if [[ $mode == replay ]]; then
          export CRAB_GY_BRANCHES=$samples
          case $category in
            land) export CRAB_LAND_AUDIT=1;;
            mill) export CRAB_GY_THEORIX_MAX=8;;
          esac
        fi
        export CRAB_DUMP_TRACES=$dir/$mode
        mkdir "$CRAB_DUMP_TRACES"
        target/release-fast/fra_card_eval --gauntlet "$deck" --pilot net67-fixes --field-mix sealed17 --field "$field" --pairs "$pairs" --threads 20 --seed "$seed" > "$dir/$mode.log" 2>&1
        test "$(find "$CRAB_DUMP_TRACES" -name '*.txt' | wc -l)" -eq "$((2*field*pairs))"
      done
      echo "$category $split $name done"
    done
  done
done
