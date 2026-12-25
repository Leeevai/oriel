#!/bin/sh
# Gives bundle.sh what it signs with, and what Apple's notaries know us by. This is only for
# the release workflow, whose secrets it takes from the environment. CONTRIBUTING.md says
# what they are. Where there are none, it does nothing.
set -eu

if [ -z "${MACOS_CERTIFICATE:-}" ]; then
    echo "There is no certificate, so this is signed for nobody in particular."
    exit
fi
umask 077
keychain="$RUNNER_TEMP/oriel.keychain-db"
password="$(uuidgen)"
security create-keychain -p "$password" "$keychain"
# It would lock itself after some minutes, and building takes longer.
security set-keychain-settings "$keychain"
security unlock-keychain -p "$password" "$keychain"
printf '%s' "$MACOS_CERTIFICATE" | base64 --decode > "$RUNNER_TEMP/certificate.p12"
security import "$RUNNER_TEMP/certificate.p12" -k "$keychain" \
    -P "${MACOS_CERTIFICATE_PASSWORD:-}" -T /usr/bin/codesign
rm "$RUNNER_TEMP/certificate.p12"
# Otherwise, codesign would ask somebody who is not there.
security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" > /dev/null
security list-keychains -d user | tr -d '"' | xargs security list-keychains -d user -s "$keychain"

identity="$(security find-identity -v -p codesigning "$keychain" |
    sed -n 's/.*"\(Developer ID Application: .*\)"$/\1/p' | head -1)"
if [ -z "$identity" ]; then
    echo "The certificate is not a valid Developer ID Application." >&2
    exit 1
fi
echo "ORIEL_IDENTITY=$identity" >> "$GITHUB_ENV"

if [ -z "${NOTARY_KEY:-}" ]; then
    echo "There is no key for the notaries, so Apple does not look at this."
    exit
fi
key="$RUNNER_TEMP/notary.p8"
printf '%s\n' "$NOTARY_KEY" > "$key"
# The key of a single person has no issuer.
echo "ORIEL_NOTARY=--key $key --key-id $NOTARY_KEY_ID${NOTARY_ISSUER:+ --issuer $NOTARY_ISSUER}" \
    >> "$GITHUB_ENV"
