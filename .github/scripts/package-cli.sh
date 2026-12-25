#!/usr/bin/env bash
# Packs baras-cli into one archive with the definitions it reads beside it, checks that the packed
# program finds them, and prints the archive's path.
#   package-cli.sh <binary> <archive name without extension> <output folder>
set -euo pipefail

binary=$1 name=$2 out=$3
root=$(cd "$(dirname "$0")/../.." && pwd)
stage=$(mktemp -d)/$name

mkdir -p "$stage/definitions" "$out"
cp "$binary" "$stage/"
cp -r "$root/definitions/encounters" "$root/definitions/effects" "$root/definitions/LICENSE.md" "$stage/definitions/"
cp "$root/LICENSE.txt" "$root/NOTICE.md" "$stage/"

# Without --definitions: the folder beside the program is the one used
printf '[20:00:00.000] [] [] [] [] ()\n' > "$(dirname "$stage")/combat_2026-01-01_20_00_00_000000.txt"
if ! log=$(cd / && env -u BARAS_DEFINITIONS "$stage/$(basename "$binary")" -v fights \
  "$(dirname "$stage")/combat_2026-01-01_20_00_00_000000.txt" 2>&1); then
  echo "$log" >&2
  exit 1
fi

out=$(cd "$out" && pwd)
case $binary in
  *.exe)
    archive=$out/$name.zip
    (cd "$(dirname "$stage")" && 7z a -tzip -bso0 "$archive" "$name")
    ;;
  *)
    archive=$out/$name.tar.gz
    tar -czf "$archive" -C "$(dirname "$stage")" "$name"
    ;;
esac
echo "$archive"
