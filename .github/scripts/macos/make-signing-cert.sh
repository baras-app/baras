#!/usr/bin/env bash
# Makes the certificate the macOS releases are signed with. Run once, by the maintainer, on Linux:
#   make-signing-cert.sh <new folder outside the repository>
#
# macOS ties a player's permissions (reading a folder, say) to the app's signature. An ad-hoc signature is a new
# one in every version; this certificate keeps it the same from one update to the next. It costs nothing, and does not
# replace notarization: the first start still needs the Gatekeeper step.
#
# Keep the folder. With another certificate every player has to grant the permissions again.
set -euo pipefail

out=${1:?usage: make-signing-cert.sh <new folder>}
if [[ -e "$out" ]]; then
  echo "$out exists already; a certificate is never replaced" >&2
  exit 1
fi
umask 077
mkdir -p "$out"
if git -C "$out" rev-parse --is-inside-work-tree > /dev/null 2>&1; then
  rmdir "$out"
  echo "$out is inside a git repository, where the key could be committed" >&2
  exit 1
fi
cd "$out"

# A config of its own: the system's would add extensions, which differ between OpenSSL versions
cat > openssl.cnf << CONFIG
[req]
prompt = no
distinguished_name = name
x509_extensions = usage
[name]
CN = BARAS Release Signing
[usage]
basicConstraints = critical,CA:false
keyUsage = critical,digitalSignature
extendedKeyUsage = critical,codeSigning
CONFIG
openssl req -x509 -config openssl.cnf -newkey rsa:3072 -sha256 -days 3650 -nodes \
  -keyout key.pem -out certificate.pem

openssl rand -hex 24 | tr -d '\n' > password.txt
# macOS's `security import` cannot read the encryption OpenSSL uses by default since version 3
openssl pkcs12 -export -name "BARAS Release Signing" \
  -inkey key.pem -in certificate.pem -out certificate.p12 -passout file:password.txt \
  -certpbe PBE-SHA1-3DES -keypbe PBE-SHA1-3DES -macalg sha1
openssl base64 -A -in certificate.p12 -out certificate.p12.base64

# Reads both back before anyone relies on them
base64 --decode < certificate.p12.base64 \
  | openssl pkcs12 -nokeys -passin file:password.txt 2> /dev/null \
  | openssl x509 -noout -subject -enddate -fingerprint -sha1
# The .p12 has it too, and under the password
rm key.pem openssl.cnf

cat << TEXT

Back up this folder now, somewhere safe: $PWD
Then hand both secrets to the release environment:

  gh secret set MACOS_SIGNING_CERTIFICATE --repo baras-app/baras --env release < "$PWD/certificate.p12.base64"
  gh secret set MACOS_SIGNING_CERTIFICATE_PASSWORD --repo baras-app/baras --env release < "$PWD/password.txt"
TEXT
