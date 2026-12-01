#!/usr/bin/env bash
# Builds Roberto.app and its disk image for Apple silicon and Intel, signed with your
# Developer ID if there is one:
#   scripts/build-app.sh               on other Macs, macOS warns on the first start
#   scripts/build-app.sh --notarize    for release; needs APPLE_API_KEY (the key's ID),
#                                      APPLE_API_ISSUER and APPLE_API_KEY_PATH (docs/RELEASING.md)
set -euo pipefail
cd "$(dirname "$0")/.."
NOTARIZE=
case "${1:-}" in
  --notarize) NOTARIZE=1; : "${APPLE_API_KEY:?}" "${APPLE_API_ISSUER:?}" "${APPLE_API_KEY_PATH:?}" ;;
  "") ;;
  *) echo "unknown option: $1" >&2; exit 1 ;;
esac
scripts/fetch-pdfium.sh
npm --prefix web ci --no-audit --no-fund
npm --prefix web run build
python3 scripts/third-party-notices.py --check
if [ -z "${APPLE_SIGNING_IDENTITY:-}" ]; then
  APPLE_SIGNING_IDENTITY="$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: .*\)"/\1/p' | head -1)"
  export APPLE_SIGNING_IDENTITY="${APPLE_SIGNING_IDENTITY:--}"
fi
# Tauri notarizes and staples the app if these are set.
KEYS=(-u APPLE_ID -u APPLE_PASSWORD)
[ -n "$NOTARIZE" ] || KEYS+=(-u APPLE_API_KEY -u APPLE_API_ISSUER -u APPLE_API_KEY_PATH)
# Panic messages name source files: without this, under the builder's home folder.
export RUSTFLAGS="--remap-path-prefix=$PWD=roberto --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=rustup"
OUT=target/universal-apple-darwin/release/bundle
# CI: no arranging of the disk image's window in Finder.
env "${KEYS[@]}" CI=true TAURI_APP_PATH=crates/roberto-app \
  web/node_modules/.bin/tauri build --target universal-apple-darwin
APP="$OUT/macos/Roberto.app"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
DMG="$OUT/dmg/Roberto_${VERSION}_universal.dmg"
codesign --verify --deep --strict "$APP"
for f in "$APP/Contents/MacOS/roberto" "$APP/Contents/Frameworks/libpdfium.dylib"; do
  case "$(lipo -archs "$f")" in "x86_64 arm64"|"arm64 x86_64") ;; *) echo "$f isn't universal." >&2; exit 1 ;; esac
done
if LC_ALL=C grep -aq "$HOME/" "$APP/Contents/MacOS/roberto"; then echo "The app contains paths under $HOME." >&2; exit 1; fi
if [ -n "$NOTARIZE" ]; then
  # The disk image needs its own ticket.
  xcrun notarytool submit "$DMG" --key "$APPLE_API_KEY_PATH" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER" --wait
  xcrun stapler staple "$DMG"
  xcrun stapler validate "$APP"
  spctl -a -vv -t exec "$APP"
  spctl -a -vv -t open --context context:primary-signature "$DMG"
fi
ls -d "$APP" "$DMG"
