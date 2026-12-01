#!/usr/bin/env bash
# Builds Roberto's Mac App Store edition: the same app, sandboxed
# (crates/roberto-app/tauri.appstore.conf.json, AppStore.entitlements).
#
#   scripts/build-app-store.sh --test      "Roberto Test" to try on this Mac
#       (io.github.micki-b.roberto-test, its own container and Keychain entry),
#       signed with your "Apple Development" identity. No profile needed.
#   scripts/build-app-store.sh             for submission: universal, with the provisioning
#       profile, as target/app-store/Roberto-<version>-<build>.pkg. Upload it with Transporter.
#   scripts/build-app-store.sh --rehearse  the same without a profile, to check the build.
#       The App Store doesn't accept the result.
#
# Submission needs (docs/RELEASING.md): ROBERTO_MAS_PROFILE, the path of the "Mac App Store
# Connect" provisioning profile, and in the keychain "Apple Distribution" and
# "3rd Party Mac Developer Installer" certificates.
set -euo pipefail
cd "$(dirname "$0")/.."
MODE="${1:---submit}"
BUNDLE_ID="io.github.micki-b.roberto"
OUT="$PWD/target/app-store"
ENTITLEMENTS="$PWD/crates/roberto-app/AppStore.entitlements"
case "$MODE" in --test|--submit|--rehearse) ;; *) echo "usage: scripts/build-app-store.sh [--test|--rehearse]" >&2; exit 1 ;; esac
mkdir -p "$OUT"

identity() { # name
  local id
  id="$(security find-identity -v | sed -n "s/.*\"\($1: .*\)\"/\1/p" | head -1)"
  [ -n "$id" ] || { echo "No \"$1\" identity in the keychain" >&2; return 1; }
  printf '%s' "$id"
}

# Tauri, without notarization (that is for the GitHub release).
tauri() {
  env -u APPLE_ID -u APPLE_PASSWORD -u APPLE_API_KEY -u APPLE_API_ISSUER -u APPLE_API_KEY_PATH \
    -u APPLE_CERTIFICATE -u APPLE_SIGNING_IDENTITY \
    TAURI_APP_PATH=crates/roberto-app web/node_modules/.bin/tauri build --bundles app \
    --config crates/roberto-app/tauri.appstore.conf.json "$@"
}

prepare() {
  scripts/fetch-pdfium.sh
  npm --prefix web ci --no-audit --no-fund
  npm --prefix web run build
}

entitled() { # app, key
  codesign -d --entitlements - --xml "$1" 2>/dev/null | plutil -convert xml1 -o - - | grep -q "<key>$2</key>" \
    || { echo "$1 lacks the entitlement $2" >&2; exit 1; }
}

# MARK: - To try

if [ "$MODE" = "--test" ]; then
  SIGN="$(identity "Apple Development")"
  prepare
  cat > "$OUT/test.conf.json" <<JSON
{
  "identifier": "$BUNDLE_ID-test",
  "productName": "Roberto Test",
  "bundle": { "macOS": { "signingIdentity": "$SIGN" } }
}
JSON
  tauri --debug --config "$OUT/test.conf.json"
  APP="target/debug/bundle/macos/Roberto Test.app"
  codesign --verify --deep --strict "$APP"
  entitled "$APP" com.apple.security.app-sandbox
  echo "Sandboxed: $APP"
  exit 0
fi

# MARK: - For submission

SIGN="$(identity "Apple Distribution")"
PKG_SIGN="$(identity "3rd Party Mac Developer Installer")"
TEAM="$(printf '%s' "$SIGN" | sed -n 's/.*(\([A-Z0-9]*\))$/\1/p')"
FILES=
SUFFIX=
if [ "$MODE" = "--submit" ]; then
  PROFILE="${ROBERTO_MAS_PROFILE:?set ROBERTO_MAS_PROFILE to the Mac App Store provisioning profile}"
  # The wrong profile would only be noticed after the upload.
  security cms -D -i "$PROFILE" > "$OUT/profile.plist"
  FOR="$(/usr/libexec/PlistBuddy -c 'Print :Entitlements:com.apple.application-identifier' "$OUT/profile.plist" 2>/dev/null || true)"
  [ "$FOR" = "$TEAM.$BUNDLE_ID" ] || { echo "The profile is for ${FOR#*.}, not for $BUNDLE_ID." >&2; exit 1; }
  ! /usr/libexec/PlistBuddy -c 'Print :ProvisionedDevices' "$OUT/profile.plist" >/dev/null 2>&1 \
    || { echo "The profile is for chosen devices, not for the App Store." >&2; exit 1; }
  # Not a quarantined copy: the App Store refuses it.
  cp "$PROFILE" "$OUT/embedded.provisionprofile"
  xattr -c "$OUT/embedded.provisionprofile"
  FILES=", \"files\": { \"embedded.provisionprofile\": \"$OUT/embedded.provisionprofile\" }"
else
  SUFFIX="-rehearsal"
fi
python3 scripts/third-party-notices.py --check
prepare

cp "$ENTITLEMENTS" "$OUT/submit.entitlements"
# PlistBuddy, not plutil: plutil reads the dots in these keys as a path.
/usr/libexec/PlistBuddy -c "Add :com.apple.application-identifier string $TEAM.$BUNDLE_ID" \
  -c "Add :com.apple.developer.team-identifier string $TEAM" "$OUT/submit.entitlements"
# Every upload needs a higher build number.
BUILD="$(date -u +%y%m%d%H%M)"
cat > "$OUT/submit.conf.json" <<JSON
{ "bundle": { "macOS": {
  "signingIdentity": "$SIGN", "entitlements": "$OUT/submit.entitlements", "bundleVersion": "$BUILD"$FILES
} } }
JSON
# Panic messages name source files: without this, under the builder's home folder.
export RUSTFLAGS="--remap-path-prefix=$PWD=roberto --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=rustup"
tauri --target universal-apple-darwin --config "$OUT/submit.conf.json"

APP="target/universal-apple-darwin/release/bundle/macos/Roberto.app"
codesign --verify --deep --strict "$APP"
entitled "$APP" com.apple.security.app-sandbox
entitled "$APP" com.apple.application-identifier
for f in "$APP/Contents/MacOS/roberto" "$APP/Contents/Frameworks/libpdfium.dylib"; do
  case "$(lipo -archs "$f")" in "x86_64 arm64"|"arm64 x86_64") ;; *) echo "$f isn't universal." >&2; exit 1 ;; esac
done
if LC_ALL=C grep -aq "$HOME/" "$APP/Contents/MacOS/roberto"; then echo "The app contains paths under $HOME." >&2; exit 1; fi
[ "$(plutil -extract CFBundleIdentifier raw "$APP/Contents/Info.plist")" = "$BUNDLE_ID" ]
[ "$(plutil -extract CFBundleVersion raw "$APP/Contents/Info.plist")" = "$BUILD" ]
VERSION="$(plutil -extract CFBundleShortVersionString raw "$APP/Contents/Info.plist")"
PKG="$OUT/Roberto-$VERSION-$BUILD$SUFFIX.pkg"
productbuild --sign "$PKG_SIGN" --component "$APP" /Applications "$PKG"
pkgutil --check-signature "$PKG" | head -2
[ -z "$SUFFIX" ] || echo "Only a rehearsal: without a profile, the App Store doesn't accept it."
echo "Built $PKG"
