#!/usr/bin/env bash
# Puts the certificate of make-signing-cert.sh into a keychain of its own on a macOS runner and has the Tauri build
# after it sign with it. Without the two secrets nothing happens, and the app is signed ad hoc as tauri.conf.json says.
#
# Env: CERTIFICATE (the .p12 in base64), CERTIFICATE_PASSWORD, RUNNER_TEMP, GITHUB_ENV
set -euo pipefail

if [[ -z "${CERTIFICATE:-}" || -z "${CERTIFICATE_PASSWORD:-}" ]]; then
  if [[ -n "${CERTIFICATE:-}${CERTIFICATE_PASSWORD:-}" ]]; then
    echo "::warning::Only one of the two macOS signing secrets is set"
  fi
  echo "No signing certificate: the app is signed ad hoc"
  exit 0
fi

umask 077
work=$(mktemp -d "$RUNNER_TEMP/signing.XXXXXX")
# Gone with the runner
keychain=$work/signing.keychain-db
keychain_password=$(openssl rand -hex 24)
base64 --decode <<< "$CERTIFICATE" > "$work/certificate.p12"

security create-keychain -p "$keychain_password" "$keychain"
# Locks itself after five minutes otherwise, in the middle of the build
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$keychain_password" "$keychain"
security import "$work/certificate.p12" -k "$keychain" -P "$CERTIFICATE_PASSWORD" -T /usr/bin/codesign
rm "$work/certificate.p12"
# Or codesign waits for someone to click Allow
security set-key-partition-list -S apple-tool:,apple: -s -k "$keychain_password" "$keychain" > /dev/null

# codesign only looks in the search list
searched=()
while IFS= read -r line; do
  line=${line#*\"}
  searched+=("${line%\"*}")
done < <(security list-keychains -d user)
security list-keychains -d user -s "$keychain" ${searched[@]+"${searched[@]}"}

# Without -v: nobody's Mac trusts a self-signed certificate, and codesign does not mind
identity=$(security find-identity -p codesigning "$keychain" | sed -n 's/^ *1) [0-9A-F]* "\(.*\)".*/\1/p' | head -n 1)
if [[ -z "$identity" ]]; then
  echo "::error::The signing certificate holds no code signing identity"
  exit 1
fi

# Fails here rather than after half an hour of compiling
cp /usr/bin/true "$work/probe"
codesign --force --sign "$identity" "$work/probe"
codesign --verify --strict "$work/probe"

echo "APPLE_SIGNING_IDENTITY=$identity" >> "$GITHUB_ENV"
echo "The app is signed as \"$identity\""
