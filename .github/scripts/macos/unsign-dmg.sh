#!/usr/bin/env bash
# Tauri signs the disk image with the same identity as the app. Signed by a certificate macOS does not trust, an image
# can be refused before the player ever sees the app, so the one that ships is made again without a signature. Then
# checks that the apps in it and in the updater's archive do carry the identity. The archive is not touched: its .sig
# was made from the bytes it has.
#   unsign-dmg.sh <identity> <image.dmg> <updater archive.app.tar.gz>
set -euo pipefail

identity=$1 image=$2 archive=$3
work=$(mktemp -d)
fail() { echo "::error::$1"; exit 1; }

# As fails the image's creation now and then: "Resource busy"
for attempt in 1 2 3; do
  if hdiutil convert "$image" -format UDZO -imagekey zlib-level=9 -ov -o "$work/unsigned.dmg"; then
    break
  fi
  [[ $attempt -lt 3 ]] || fail "The disk image could not be made again"
  sleep 10
done
hdiutil verify -quiet "$work/unsigned.dmg"
if codesign --display "$work/unsigned.dmg" 2> /dev/null; then
  fail "The new disk image is still signed"
fi

check_app() {
  codesign --verify --deep --strict "$1" || fail "The signature of the app in $2 is broken"
  # Captured first: grep -q closing the pipe early would fail it under pipefail
  local signature
  signature=$(codesign --display --verbose=2 "$1" 2>&1)
  grep -qxF "Authority=$identity" <<< "$signature" || fail "The app in $2 is not signed as $identity"
  # What macOS remembers a permission by: the certificate, and not one version's bytes (cdhash)
  signature=$(codesign --display --requirements - "$1" 2>&1)
  echo "$signature"
  ! grep -qF cdhash <<< "$signature" || fail "The identity of the app in $2 changes with every version"
}

mkdir "$work/mount" "$work/archive"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$work/mount" "$work/unsigned.dmg"
check_app "$work/mount/BARAS.app" "the disk image"
hdiutil detach -quiet "$work/mount" || hdiutil detach -quiet -force "$work/mount"
tar -xzf "$archive" -C "$work/archive"
check_app "$work/archive/BARAS.app" "the updater's archive"

mv "$work/unsigned.dmg" "$image"
echo "$(basename "$image") is unsigned, and the apps in it and in $(basename "$archive") are signed as $identity"
