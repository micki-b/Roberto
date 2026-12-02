#!/usr/bin/env bash
# Builds Roberto's Windows installer (NSIS, per user, x64), in Git Bash on
# Windows with Visual Studio's C++ tools (docs/WINDOWS.md):
#   scripts/build-app-windows.sh    unsigned, for trying: SmartScreen warns
#
# Signed when the release workflow has set up Azure Artifact Signing
# (ROBERTO_SIGNTOOL, ROBERTO_SIGN_DLIB, ROBERTO_SIGN_METADATA, and GitHub's
# OIDC token): pdfium.dll here, then Tauri signs roberto.exe, the uninstaller
# and the installer, each with scripts/windows-sign.ps1. Then every signature
# is checked, also of the files inside the installer.
set -euo pipefail
case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) ;; *) echo "This builds the Windows installer: run it in Git Bash on Windows." >&2; exit 1 ;; esac
cd "$(dirname "$0")/.."
ROOT="$(pwd -W)"
scripts/fetch-pdfium.sh
scripts/fetch-tesseract.sh
npm --prefix web ci --no-audit --no-fund
npm --prefix web run build

CONF=()
SIGNED=
if [ -n "${ROBERTO_SIGN_METADATA:-}" ]; then
  SIGNED=1
  SIGN="$(cygpath -w "$ROOT/scripts/windows-sign.ps1")"
  # Tauri bundles pdfium.dll as it is.
  pwsh -NoProfile -File "$SIGN" "$(cygpath -w "$ROOT/vendor/pdfium/pdfium.dll")"
  mkdir -p target
  printf '{"bundle":{"windows":{"signCommand":"pwsh -NoProfile -File %s %%1"}}}\n' "${SIGN//\\/\\\\}" > target/windows-sign.conf.json
  CONF=(--config target/windows-sign.conf.json)
  echo "Signing with Azure Artifact Signing"
else
  echo "Not signing: Azure Artifact Signing isn't set up here."
fi

# Panic messages name source files: without this, under the builder's user folder.
win() { cygpath -w "$1"; }
export RUSTFLAGS="--remap-path-prefix=$(win "$ROOT")=roberto --remap-path-prefix=$(win "${CARGO_HOME:-$HOME/.cargo}")=cargo --remap-path-prefix=$(win "${RUSTUP_HOME:-$HOME/.rustup}")=rustup"
TAURI_APP_PATH=crates/roberto-app web/node_modules/.bin/tauri build --bundles nsis "${CONF[@]}"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
SETUP="target/release/bundle/nsis/Roberto_${VERSION}_x64-setup.exe"
[ -f "$SETUP" ] || { echo "$SETUP is missing." >&2; exit 1; }
# Tesseract's C code keeps its source paths: built under the user folder, the
# program names it. Releases are built on GitHub; on a PC it's only a warning.
PROFILE="$(win "${USERPROFILE:-}" 2>/dev/null || true)"
if [ -n "$PROFILE" ] && LC_ALL=C grep -aqiF -e "$PROFILE\\" -e "${PROFILE//\\//}/" target/release/roberto.exe; then
  echo "roberto.exe contains paths under $PROFILE." >&2
  [ -z "$SIGNED" ] || exit 1
fi

if [ -n "$SIGNED" ]; then
  # Tauri signs roberto.exe before packing it and leaves target/release's copy
  # unsigned: what counts is inside the installer.
  INSIDE="$(mktemp -d)"; trap 'rm -rf "${INSIDE:?}"' EXIT
  7z x "$SETUP" -o"$(win "$INSIDE")" -y >/dev/null
  pwsh -NoProfile -File "$(win "$ROOT/scripts/windows-verify.ps1")" "$(win "$SETUP")" "$(win "$INSIDE")"
fi
ls -l "$SETUP"
