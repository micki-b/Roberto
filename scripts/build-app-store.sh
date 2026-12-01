#!/usr/bin/env bash
# Builds Roberto's Mac App Store edition: the same app, sandboxed
# (crates/roberto-app/tauri.appstore.conf.json, AppStore.entitlements).
#
#   scripts/build-app-store.sh --test   "Roberto Test" to try on this Mac
#       (io.github.micki-b.roberto-test, its own container and Keychain entry),
#       signed with your "Apple Development" identity. No profile needed.
#
# Packaging for submission isn't written yet.
set -euo pipefail
cd "$(dirname "$0")/.."
[ "${1:-}" = "--test" ] || { echo "usage: scripts/build-app-store.sh --test" >&2; exit 1; }

SIGN="$(security find-identity -v -p codesigning | sed -n 's/.*"\(Apple Development: .*\)"/\1/p' | head -1)"
[ -n "$SIGN" ] || { echo "No \"Apple Development\" identity in the keychain" >&2; exit 1; }
scripts/fetch-pdfium.sh
npm --prefix web ci --no-audit --no-fund
npm --prefix web run build
OUT=target/app-store
mkdir -p "$OUT"
cat > "$OUT/test.conf.json" <<JSON
{
  "identifier": "io.github.micki-b.roberto-test",
  "productName": "Roberto Test",
  "bundle": { "macOS": { "signingIdentity": "$SIGN" } }
}
JSON
# Notarization is for the GitHub release: keep Tauri from trying.
env -u APPLE_ID -u APPLE_PASSWORD -u APPLE_API_KEY -u APPLE_API_ISSUER -u APPLE_API_KEY_PATH \
  TAURI_APP_PATH=crates/roberto-app web/node_modules/.bin/tauri build --debug --bundles app \
  --config crates/roberto-app/tauri.appstore.conf.json --config "$OUT/test.conf.json"
APP="target/debug/bundle/macos/Roberto Test.app"
codesign --verify --deep --strict "$APP"
codesign -d --entitlements - "$APP" 2>/dev/null | grep -q app-sandbox \
  || { echo "Not sandboxed?" >&2; exit 1; }
echo "Sandboxed: $APP"
