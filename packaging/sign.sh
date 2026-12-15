#!/usr/bin/env bash
# Sign each file in a folder of downloads with the release key, as FILE.minisig beside it,
# and check each signature with the public key, packaging/magiccraft-release.pub, before the
# release is published. The trusted comment names the version and the file
# ("MagicCraft 0.3.0 magiccraft-0.3.0-x86_64-linux.tar.gz"), which the app checks before it
# installs an update.
#
#   MINISIGN_SECRET_KEY=... MINISIGN_PASSWORD=... packaging/sign.sh 0.3.0 dist
#
# MINISIGN_SECRET_KEY is the whole secret key file and MINISIGN_PASSWORD its password, from
# the repository's secrets. To try it with a key pair of your own, set PUBLIC_KEY to its
# public key file.
set -euo pipefail

version="${1:?give the version, e.g. 0.3.0}"
dir="${2:?give the folder of downloads, e.g. dist}"
public="${PUBLIC_KEY:-$(cd "$(dirname "$0")" && pwd)/magiccraft-release.pub}"

fail() {
  echo "::error::$*" >&2
  exit 1
}
[ -n "${MINISIGN_SECRET_KEY:-}" ] || fail "The MINISIGN_SECRET_KEY secret isn't set, so the downloads can't be signed"
[ -n "${MINISIGN_PASSWORD:-}" ] || fail "The MINISIGN_PASSWORD secret isn't set, so the downloads can't be signed"
command -v minisign > /dev/null || fail "minisign isn't installed"
[ -f "$public" ] || fail "There's no public key at $public to check the signatures with"
public="$(cd "$(dirname "$public")" && pwd)/$(basename "$public")"

# The secret key goes in a file only this user can read, removed however the script ends.
umask 077
key="$(mktemp)"
trap 'rm -f "$key"' EXIT
chmod 600 "$key"
printf '%s\n' "$MINISIGN_SECRET_KEY" > "$key"

cd "$dir"
rm -f -- *.minisig
shopt -s nullglob
files=()
for file in *; do
  if [ -f "$file" ]; then files+=("$file"); fi
done
[ ${#files[@]} -gt 0 ] || fail "There's nothing in $dir to sign"

for file in "${files[@]}"; do
  comment="MagicCraft $version $file"
  # minisign reads the password from its input when that isn't a terminal.
  if ! said="$(printf '%s\n' "$MINISIGN_PASSWORD" | minisign -S -s "$key" -m "$file" -t "$comment" 2>&1 > /dev/null)"; then
    fail "Couldn't sign $file (${said##*$'\n'}): are MINISIGN_SECRET_KEY and MINISIGN_PASSWORD the key and its password?"
  fi
  checked="$(minisign -V -p "$public" -m "$file" 2>&1)" ||
    fail "The signature of $file doesn't check out with $public (${checked//$'\n'/ }): is MINISIGN_SECRET_KEY the secret key that goes with it?"
  grep -qxF "Trusted comment: $comment" <<< "$checked" ||
    fail "The signature of $file doesn't say \"$comment\": ${checked//$'\n'/ }"
  echo "Signed $file: $comment"
done
