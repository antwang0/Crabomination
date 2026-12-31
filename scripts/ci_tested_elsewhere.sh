#!/usr/bin/env bash
# Is another run of a workflow already testing this commit? Prints that run's
# address, or nothing when this run is the one to do the work.
#
#   scripts/ci_tested_elsewhere.sh WORKFLOW JOB     (e.g. tests.yml "Rules and cards")
#
# One push often moves several branches to the same commit, and each branch
# starts a run of its own: `cccdee05f` was tested four times over at once
# (2026-12-24), at 70-80 machine-minutes a run. A commit's checks show on the
# commit, whichever branch's run they came from, so one run is enough.
#
# Who does the work: main always (only its libraries are kept for the other
# branches, see tests.yml), and otherwise the oldest run still going. A run
# that has finished counts only if JOB passed in it: one that left the work to
# another run ends as a success too. If that other run is then stopped by a
# newer push to its branch, the commit goes untested; start one by hand.
#
# Reads GITHUB_REPOSITORY, GITHUB_SHA, GITHUB_RUN_ID, GITHUB_REF and
# GITHUB_EVENT_NAME as Actions sets them, and GH_TOKEN (`actions: read`).
set -euo pipefail
workflow=$1 job=$2

# A tag, a pull request's merge and a run started by hand are never skipped.
[[ $GITHUB_EVENT_NAME == push && $GITHUB_REF == refs/heads/* && $GITHUB_REF != refs/heads/main ]] || exit 0

runs=$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/$workflow/runs?head_sha=$GITHUB_SHA&event=push&per_page=100" \
  --jq '.workflow_runs[] | [.id, .status, .conclusion // "none", .head_branch, .html_url] | @tsv')

while IFS=$'\t' read -r id status conclusion branch url; do
  [[ -z $id || $id == "$GITHUB_RUN_ID" ]] && continue
  if [[ $status != completed ]]; then
    if [[ $branch == main || $id -lt $GITHUB_RUN_ID ]]; then echo "$url"; exit 0; fi
  elif [[ $conclusion == success ]]; then
    passed=$(gh api "repos/$GITHUB_REPOSITORY/actions/runs/$id/jobs?per_page=100" \
      --jq "any(.jobs[]; .name == \"$job\" and .conclusion == \"success\")")
    if [[ $passed == true ]]; then echo "$url"; exit 0; fi
  fi
done <<< "$runs"
