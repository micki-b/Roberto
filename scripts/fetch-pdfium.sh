#!/usr/bin/env bash
# Downloads the prebuilt PDFium library (https://github.com/bblanchon/pdfium-binaries)
# into vendor/pdfium/: on a Mac for Apple silicon and Intel in one file, on Windows
# (Git Bash) for x64. The version must match the `pdfium_XXXX` feature in
# crates/redactor-core/Cargo.toml; with a new version, update the checksums (the
# release page lists them).
set -euo pipefail
VERSION=8125
DEST="$(cd "$(dirname "$0")/.." && pwd)/vendor/pdfium"
sum() {
  case "$1" in
    pdfium-mac-arm64) echo 4939bd935ac83ddc09a3a4f038bc43a19cea1660316a3667f26cb07a070e139d ;;
    pdfium-mac-x64)   echo 8a5193535b80c7215d8932f6647ae5097465b6dba2811602c21e120c2af112b0 ;;
    pdfium-win-x64)   echo 9a964261760cff52570aabf038ab346d3a5034dd8b30d0d5fe8861235d356b8b ;;
  esac
}
case "$(uname -s)" in
  Darwin) ASSETS=(pdfium-mac-arm64 pdfium-mac-x64); STAMP="$VERSION-universal" ;;
  MINGW*|MSYS*|CYGWIN*) ASSETS=(pdfium-win-x64); STAMP="$VERSION-win-x64" ;;
  *) echo "Only macOS and Windows (in Git Bash) are supported." >&2; exit 1 ;;
esac
if [ "$(cat "$DEST/VERSION" 2>/dev/null)" = "$STAMP" ]; then echo "PDFium $VERSION is already there"; exit 0; fi
TMP="$(mktemp -d)"; trap 'rm -rf "${TMP:?}"' EXIT
for ASSET in "${ASSETS[@]}"; do
  # Any failure is tried again (GitHub sometimes answers with errors curl wouldn't retry);
  # the checksum decides what is accepted.
  curl -fsSL --retry 5 --retry-all-errors --connect-timeout 20 --speed-limit 1000 --speed-time 60 "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F${VERSION}/$ASSET.tgz" -o "$TMP/$ASSET.tgz"
  if command -v sha256sum >/dev/null; then CHECK=(sha256sum -c -); else CHECK=(shasum -a 256 -c -); fi
  echo "$(sum "$ASSET")  $TMP/$ASSET.tgz" | "${CHECK[@]}" >/dev/null || { echo "$ASSET.tgz isn't the expected file." >&2; exit 1; }
  mkdir "$TMP/$ASSET" && tar -xzf "$TMP/$ASSET.tgz" -C "$TMP/$ASSET"
done
mkdir -p "$DEST"
if [ "$(uname -s)" = Darwin ]; then
  lipo -create "$TMP"/pdfium-mac-*/lib/libpdfium.dylib -output "$DEST/libpdfium.dylib"
else
  cp "$TMP/pdfium-win-x64/bin/pdfium.dll" "$DEST/"
fi
cp "$TMP/${ASSETS[0]}/LICENSE" "$DEST/LICENSE-pdfium.txt"
mkdir -p "$DEST/licenses" && cp "$TMP/${ASSETS[0]}/licenses/"* "$DEST/licenses/"
echo "$STAMP" > "$DEST/VERSION"; echo "PDFium $VERSION → $DEST"
