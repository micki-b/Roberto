# Roberto for Windows

Plan and status. Windows 10 22H2 and 11, x64 (Arm PCs run it emulated). A signed installer on the same GitHub release as the Mac app.

## Decisions

Taken 2026-12-01:

- **Signing:** Windows has no notarization; its counterpart is an Authenticode signature with a timestamp, which SmartScreen and Defender check. Azure Artifact Signing, with the account and certificate profile Rupert uses (names in Rupert's `docs/RELEASING.md`). GitHub signs in with its OIDC token: no password or key in the repository's secrets. SmartScreen may still warn on the first releases, until signed downloads have built a reputation.
- **Reading scans:** Tesseract 5. The Mac keeps Apple Vision.
- **Languages:** English, German, French, Spanish, Italian, Portuguese and Dutch (`tessdata_best`).
- **x64 only.** One installer, NSIS, per user (no administrator).
- **Trying it:** on a Windows PC before each release, as with the Mac's disk image.

## What changes

The engine is portable except reading pages; the window is web code, which Tauri shows in WebView2 on Windows. The rest is in three places:

| Where | Mac | Windows |
|---|---|---|
| Words on pictures | Vision | Tesseract, linked statically (C API; vcpkg); pixels handed over in memory, no files |
| Bar codes | Vision | `rxing` (Apache-2.0) |
| Faces | Vision | `Windows.Media.FaceAnalysis.FaceDetector` (part of Windows, local) |
| Saved list's key | Keychain | Credential Manager (`keyring`'s `windows-native`) |
| Saved list | `~/Library/Application Support/Redactor` | `%APPDATA%\Redactor` |
| PDFium | `Frameworks/libpdfium.dylib` | `pdfium.dll` next to `roberto.exe`, signed |
| Window address | `roberto://localhost/` | `http://roberto.localhost/` (WebView2) |
| Title bar | drawn by the page | Windows' own; no room for the Mac's buttons |
| Keys | ⌘ | Ctrl; F1 for Help |

Fail closed as on the Mac: if Tesseract, a language's data or the face detector is missing or fails, reading the page is `Unsupported`. Words Tesseract isn't sure of (its confidence) make findings `unsure`. Tesseract doesn't read handwriting, which Vision partly does; Help and the README say so.

Seven languages at once make Tesseract several times slower. The person picks which to read (default: English and the system's language). All seven `best` files add about 70–90 MB.

**Nothing leaves the PC:** WebView2 checks addresses with SmartScreen unless told not to (`--disable-features=msSmartScreenProtection`). Confirm with a network monitor on the PC that Roberto connects to nothing but a local AI.

## Phases

1. **Builds and unit tests on Windows** — in review. `fetch-pdfium.sh` fetches `pdfium.dll` in Git Bash; `icons/icon.ico` (`docs/icon-concepts/make-ico.py`); a Windows job in CI; `.gitattributes` keeps scripts LF. Opening a document fails as `Unsupported` there, because every page is read.
2. **Reading pages** — Tesseract, `rxing`, the face detector in `ocr.rs`; language choice in Settings; tessdata shipped with the app. Then the whole `cargo test` runs on Windows, and `examples/find` on each scanned fixture alone gives what it gives on the Mac.
3. **The app** — window address, title bar, menu (Exit, no Hide; About as a dialog with the support link), `support::open` with `ShellExecuteW`, saved list, Ctrl and wording ("this PC", Credential Manager) in Help and Setup, edition in the status bar, WebView2's SmartScreen off.
4. **Installer and signing** — NSIS bundle, WebView2 bootstrapper embedded, `bundle.windows.signCommand` → `scripts/windows-sign.ps1` (as Rupert's) for `roberto.exe`, `pdfium.dll`, the uninstaller and the installer; `signtool verify /pa` on each. `scripts/build-app-windows.sh`.
5. **Release** — a Windows job in `release.yml` (`environment: release`, `id-token: write`) adds the `.exe` to the draft and `SHA256SUMS.txt`; third-party notices for Windows crates, Tesseract, Leptonica and their image libraries; RELEASING, DESIGN, README, PRIVACY, CHANGELOG and the website.

Before phase 5, once: in Azure, add a federated credential for this repository (environment `release`) to the app registration Rupert signs with, then give the `release` environment here `AZURE_CLIENT_ID`, `AZURE_TENANT_ID` and the three `AZURE_SIGNING_*` variables (Rupert's `docs/RELEASING.md` has the steps).

## On a Windows PC

Rust (MSVC), Visual Studio Build Tools (C++), Node 22, Git for Windows, uv. In Git Bash:

```sh
scripts/fetch-pdfium.sh
npm --prefix web ci && npm --prefix web run build
cargo test --lib
```

The app builds (`cargo build -p roberto-app`), but its window stays empty until phase 3: it only allows the Mac's address. Start test copies with `REDACTOR_NO_SAVED=1`, and use only made-up documents (`scripts/make_fixtures.py`), as on the Mac.

From a Mac, a quick check that it still compiles for Windows (`rustup target add x86_64-pc-windows-msvc`; `llvm-rc` from Homebrew's `llvm`):

```sh
PATH="$(brew --prefix llvm)/bin:$PATH" cargo check --workspace --target x86_64-pc-windows-msvc
```
