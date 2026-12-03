#!/usr/bin/env bash
# Tesseract, for reading scanned pages on Windows (docs/WINDOWS.md).
#
# Everywhere: the language data (tessdata_best) into vendor/tessdata/, also for
# the `tesseract` feature on a Mac. On Windows (in Git Bash, with Visual Studio's
# C++ tools) also Tesseract and Leptonica, built as static libraries with vcpkg
# into vendor/tesseract/ (lib/, licenses/). That takes a while the first time;
# the result is kept until this script or the triplet changes.
#
# Without curl and libarchive (reading pictures from the internet and data from
# archives) and without GIF, WebP and JPEG 2000 in Leptonica: Roberto hands
# Tesseract pixels, nothing else. vcpkg's ports require all of those, so
# scripts/vcpkg/ports has copies of the two ports that leave them out.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DATA="$ROOT/vendor/tessdata"
TESSDATA=4.1.0
sum() {
  case "$1" in
    eng) echo 8280aed0782fe27257a68ea10fe7ef324ca0f8d85bd2fd145d1c2b560bcb66ba ;;
    deu) echo 8407331d6aa0229dc927685c01a7938fc5a641d1a9524f74838cdac599f0d06e ;;
    fra) echo 907743d98915c91a3906dfbf6e48b97598346698fe53aaa797e1a064ffcac913 ;;
    spa) echo e2c1ffdad8b30f26c45d4017a9183d3a7f9aa69e59918be4f88b126fac99ab2c ;;
    ita) echo 8df9c89176fb93f56bf4b2d4ede04c01c1f31d4b7697fbd76cc336df700f3f38 ;;
    por) echo 711de9dbb8052067bd42f16b9119967f30bada80d57e2ef24f65d09f531adb04 ;;
    nld) echo 92e7a1ad4bf8082e268de57c7823316ec024935702c6ed2a1e473b3a071aa733 ;;
    LICENSE) echo a6cba85bc92e0cff7a450b1d873c0eaa2e9fc96bf472df0247a26bec77bf3ff9 ;;
  esac
}
check() { if command -v sha256sum >/dev/null; then sha256sum -c - >/dev/null; else shasum -a 256 -c - >/dev/null; fi; }
get() { # url, file, name for the checksum
  if [ -f "$2" ] && echo "$(sum "$3")  $2" | check 2>/dev/null; then return; fi
  # Any failure is tried again; the checksum decides what is accepted.
  curl -fsSL --retry 5 --retry-all-errors --connect-timeout 20 --speed-limit 1000 --speed-time 60 "$1" -o "$2.part"
  echo "$(sum "$3")  $2.part" | check || { rm -f "$2.part"; echo "$(basename "$2") isn't the expected file." >&2; exit 1; }
  mv "$2.part" "$2"
}
mkdir -p "$DATA"
for L in eng deu fra spa ita por nld; do
  get "https://github.com/tesseract-ocr/tessdata_best/raw/$TESSDATA/$L.traineddata" "$DATA/$L.traineddata" "$L"
done
get "https://github.com/tesseract-ocr/tessdata_best/raw/$TESSDATA/LICENSE" "$DATA/LICENSE" LICENSE
echo "Language data → $DATA"

case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) ;; *) exit 0 ;; esac

VCPKG_TAG=2026.10.16
VCPKG_COMMIT=5d4a3dc90c0b3773f3bac81bf41297b54328f471
OUT="$ROOT/vendor/tesseract"
# The licenses of what is linked, and versions (VERSIONS.txt): the third-party
# notices are made from scripts/vcpkg/licenses, so a build must match it.
same_licenses() {
  if ! diff -r "$ROOT/scripts/vcpkg/licenses" "$OUT/licenses" >/dev/null 2>&1; then
    echo "The libraries built, or their licenses, differ from scripts/vcpkg/licenses, which the third-party notices are made from. If that's expected: copy vendor/tesseract/licenses there, then run scripts/third-party-notices.py." >&2
    exit 1
  fi
}
STAMP="$VCPKG_TAG $(find "$0" "$ROOT/scripts/vcpkg" -type f -not -path '*/licenses/*' | LC_ALL=C sort | xargs cat | sha256sum | cut -c1-16)"
if [ "$(cat "$OUT/VERSION" 2>/dev/null)" = "$STAMP" ]; then same_licenses; echo "Tesseract is already built"; exit 0; fi

export VCPKG_DISABLE_METRICS=1
VCPKG="$ROOT/vendor/vcpkg"
if [ "$(git -C "$VCPKG" rev-parse HEAD 2>/dev/null)" != "$VCPKG_COMMIT" ] || [ ! -f "$VCPKG/vcpkg.exe" ]; then
  rm -rf "$VCPKG"
  git init -q "$VCPKG"
  git -C "$VCPKG" fetch -q --depth 1 https://github.com/microsoft/vcpkg "$VCPKG_COMMIT"
  git -C "$VCPKG" checkout -q FETCH_HEAD
  # Downloads vcpkg.exe, checked against the checksum in that commit.
  cmd //c "$(cygpath -w "$VCPKG/bootstrap-vcpkg.bat")" -disableMetrics
fi
TMP="$(mktemp -d)"; trap 'rm -rf "${TMP:?}"' EXIT
# Not from the repository's folder: no vcpkg.json there to pick up.
(cd "$TMP" && "$VCPKG/vcpkg.exe" install tesseract \
  --classic --triplet x64-windows-roberto --clean-after-build \
  --overlay-triplets="$(cygpath -w "$ROOT/scripts/vcpkg")" \
  --overlay-ports="$(cygpath -w "$ROOT/scripts/vcpkg/ports")" \
  --x-install-root="$(cygpath -w "$TMP/installed")")
BUILT="$TMP/installed/x64-windows-roberto"
for unwanted in giflib libwebp openjpeg curl libarchive openssl; do
  if [ -d "$BUILT/share/$unwanted" ]; then echo "vcpkg built $unwanted, which Roberto must not contain." >&2; exit 1; fi
done
rm -rf "$OUT" && mkdir -p "$OUT/lib" "$OUT/licenses"
for f in "$BUILT"/lib/*.lib; do
  case "$(basename "$f")" in
    # libjpeg-turbo's other interface repeats the same functions.
    turbojpeg*) ;;
    *) cp "$f" "$OUT/lib/" ;;
  esac
done
for d in "$BUILT"/share/*/; do
  port="$(basename "$d")"
  case "$port" in vcpkg-*) continue ;; esac
  [ -f "$d/copyright" ] && cp "$d/copyright" "$OUT/licenses/$port.txt"
done
"$VCPKG/vcpkg.exe" list --classic --x-install-root="$(cygpath -w "$TMP/installed")" |
  awk '$1 ~ /:x64-windows-roberto$/ && $1 !~ /\[/ { sub(/:.*/, "", $1); print $1, $2 }' | LC_ALL=C sort > "$OUT/licenses/VERSIONS.txt"
echo "$STAMP" > "$OUT/VERSION"
same_licenses
ls "$OUT/lib" "$OUT/licenses"; echo "Tesseract → $OUT"
