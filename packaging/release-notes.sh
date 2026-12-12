#!/usr/bin/env bash
# Print a version's section of CHANGELOG.md, for its release notes. Fails when there is
# no section for the version, or when it still says it isn't released.
#
#   packaging/release-notes.sh 0.1.0
set -euo pipefail

version="${1:?give the version, e.g. 0.1.0}"
changelog="$(cd "$(dirname "$0")/.." && pwd)/CHANGELOG.md"

heading="$(grep -m1 -E "^## \[?${version//./\\.}\]?( |$)" "$changelog" || true)"
if [ -z "$heading" ]; then
  echo "CHANGELOG.md has no section for $version" >&2
  exit 1
fi
if [[ "$heading" == *"not released"* ]]; then
  echo "CHANGELOG.md still says $version isn't released: put the date in its heading" >&2
  exit 1
fi

awk -v heading="$heading" '
  $0 == heading { found = 1; next }
  found && /^## / { exit }
  found { print }
' "$changelog" | sed -e '/./,$!d'
