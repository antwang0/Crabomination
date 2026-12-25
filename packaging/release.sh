#!/bin/bash
# The release of the tag that `.github/workflows/downloads.yml` runs for.
#
#     packaging/release.sh hold            before the downloads are built
#     packaging/release.sh fill FILE...    with them
#
# One made on the website is public hours before it has its downloads. It is held
# back as a pre-release, which no link and no game leads to, and becomes the
# latest release once it has them. A tag without a release gets a draft.
set -euo pipefail

tag=$GITHUB_REF_NAME
title="Crabomination ${tag#v}"
standing=$(dirname "$0")/release.md
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# A field of the release, or "none" if the tag has none.
look() {
  if gh release view "$tag" --json "$1" --jq "$2" 2> "$tmp/error"; then return; fi
  if grep -qx "release not found" "$tmp/error"; then echo none; return; fi
  cat "$tmp/error" >&2
  return 1
}

files=$(look assets '.assets | length')
case $1 in
  hold)
    if [ "$files" = 0 ]; then
      gh release edit "$tag" --prerelease
      echo "Held back until it has its downloads."
    fi
    ;;
  fill)
    shift
    if [ "$files" = none ]; then
      gh release create "$tag" --draft --verify-tag --title "$title" --notes-file "$standing" "$@"
      echo "::notice::The draft is on the Releases page. Publish it there."
      exit
    fi
    gh release upload "$tag" --clobber "$@"
    if [ "$(look isPrerelease .isPrerelease)" = true ]; then
      # What was written on the website stays, above what every release says.
      look body .body > "$tmp/notes"
      grep -q crabomination-windows.zip "$tmp/notes" || { echo; cat "$standing"; } >> "$tmp/notes"
      name=$(look name .name)
      [ -n "$name" ] && [ "$name" != "$tag" ] && title=$name
      gh release edit "$tag" --title "$title" --notes-file "$tmp/notes" --prerelease=false --latest
      echo "::notice::$title is out."
    fi
    ;;
esac
