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
| Words on pictures | Vision | Tesseract 5.5, linked statically (C API; vcpkg, with copies of its ports in scripts/vcpkg/ports that leave out curl, libarchive and Leptonica's GIF, WebP and JPEG 2000); pixels handed over in memory, no files |
| Bar codes | Vision | `rxing` (Apache-2.0); its places grown to the code's blank margin |
| Faces | Vision | `Windows.Media.FaceAnalysis.FaceDetector` (part of Windows, local) |
| Saved list's key | Keychain | Credential Manager (`keyring`'s `windows-native`) |
| Saved list | `~/Library/Application Support/Redactor` | `%APPDATA%\Redactor` |
| PDFium | `Frameworks/libpdfium.dylib` | `pdfium.dll` next to `roberto.exe`, signed |
| Window address | `roberto://localhost/` | `http://roberto.localhost/` (WebView2) |
| Title bar | drawn by the page | Windows' own; no room for the Mac's buttons. The page's bar below it has only Start over (0.1.3) |
| Keys | ⌘ | Ctrl; F1 for Help |
| Menu | menu bar | none (0.1.3): the window's ✕, F1 and the question mark; Help ends with About |

Fail closed as on the Mac: if Tesseract, a language's data or the face detector is missing or fails, reading the page is `Unsupported`. Words Tesseract reads with a confidence below 80 make what is found in them `unsure`. Tesseract doesn't read handwriting, which Vision partly does; Help and the README say so.

Seven languages at once make Tesseract several times slower, so it reads English and one more: the system's language, unless the person picks another under Documents (a change applies to PDFs added after it). The seven `best` files are 67 MB.

On the made-up documents, each opened alone, Tesseract and rxing find what Vision finds (147 findings, boxes within 3 pt; bar codes within 1 pt). Tesseract read one address right that Vision misread; on the fax-quality scan it marks four findings `unsure`.

Tesseract opens its language data with the process's code page. The app's manifest (`crates/roberto-app/windows/roberto.manifest`) sets UTF-8, so a folder name with letters such as ü works (a user name, in the per-user install folder). Programs without it (tests, the development server) fail there, as `Unsupported`.

**Nothing leaves the PC:** WebView2 checks addresses with SmartScreen unless told not to; wry starts it with `--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection`, so Roberto passes no browser arguments of its own (they would replace those). Confirm with a network monitor on the PC that Roberto connects to nothing but a local AI.

## Phases

1. **Builds and unit tests on Windows** — done. `fetch-pdfium.sh` fetches `pdfium.dll` in Git Bash; `icons/icon.ico` (`docs/icon-concepts/make-ico.py`); a Windows job in CI; `.gitattributes` keeps scripts LF. Opening a document fails as `Unsupported` there, because every page is read.
2. **Reading pages** — done. `ocr/tesseract.rs`, `ocr/codes.rs` (rxing), `ocr/faces.rs`; `scripts/fetch-tesseract.sh` (language data everywhere; on Windows Tesseract built with vcpkg into `vendor/tesseract`, linked by `crates/redactor-core/build.rs`); the server and app tell the engine where the language data is (`ocr::use_data`). The whole `cargo test` runs in the Windows job. Faces: no made-up document has one, so they are tried on the PC. The `tesseract` feature runs Tesseract and rxing on a Mac, to work on them there.
3. **The app** — done. Language choice under Documents (`scan_language`); manifest with the UTF-8 code page; `tauri.windows.conf.json` puts `pdfium.dll` and `tessdata` next to `roberto.exe`; window address `http://roberto.localhost/`; Windows' title bar; menu File ▸ Exit and Help (F1, Support, About as a dialog with the support link); `support::open` with `ShellExecuteW`; saved list in `%APPDATA%\Redactor`, key in Credential Manager; the page knows the system (`redactor-os`): Ctrl, F1 and wording in Help, Setup and tooltips; edition "Windows" in the status bar. To try on the PC: the window, menu, About, the support link, saving, the saved list, closing with documents open, a folder name with ü, faces.
4. **Installer and signing** — done. `scripts/build-app-windows.sh` builds `Roberto_<version>_x64-setup.exe` (NSIS, per user, into `%LOCALAPPDATA%\Roberto`; WebView2's bootstrapper embedded, for PCs without WebView2). Signed where the release workflow sets up Azure Artifact Signing: `scripts/windows-sign.ps1` (as Rupert's, GitHub's OIDC token) signs `pdfium.dll` first, then Tauri signs `roberto.exe`, the uninstaller and the installer (`bundle.windows.signCommand`, written by the script); `scripts/windows-verify.ps1` then requires a valid, timestamped signature on the installer and on what 7-Zip unpacks from it. Uninstalling with "Delete the application data" also deletes the saved list and its key (`windows/hooks.nsh`). CI builds the unsigned installer, installs it, starts Roberto for 20 seconds and uninstalls it, and keeps the installer for a week (artifact `windows-installer-unsigned`) to try on the PC. Signing itself is first tried in phase 5.
5. **Release** — done; first released in 0.1.2. A `windows` job in `release.yml` (`environment: release`, `id-token: write`) builds and signs the installer, and `publish` adds it to the draft and to `SHA256SUMS.txt`; it publishes whatever was built, so a failed Mac or Windows build doesn't hold up the other (a locally built file can be added: RELEASING). Third-party notices have an "In" column (Mac, Windows) and list Tesseract, Leptonica, their image libraries (versions and licence texts from the Windows build, kept in `scripts/vcpkg/licenses`; `fetch-tesseract.sh` stops if they differ) and the language data. README, PRIVACY, DESIGN, CHANGELOG; the website offers Windows only once the published release has the installer (its build, in the website's own repository).

Before the first signed release, once: RELEASING ▸ Windows ▸ Once (restrict the `release` environment to `v*` tags, add the federated credential in Azure, then the secrets and variables).

## On a Windows PC

Rust (MSVC), Visual Studio Build Tools (C++), Node 22, Git for Windows, uv. In Git Bash:

```sh
scripts/fetch-pdfium.sh
scripts/fetch-tesseract.sh      # the first time builds Tesseract: a while
npm --prefix web ci && npm --prefix web run build
uv run --no-project --with reportlab --with pypdf --with pillow --with fpdf2 --with cryptography python scripts/make_fixtures.py
cargo test
```

The app: `cargo build -p roberto-app` (after both fetch scripts: it copies `pdfium.dll` and `tessdata` next to the program), then `REDACTOR_NO_SAVED=1 target/debug/roberto.exe`. Start test copies with `REDACTOR_NO_SAVED=1`, and use only made-up documents (`scripts/make_fixtures.py`), as on the Mac.

On a Mac, Windows' way of reading pages (Vision still finds faces): `brew install tesseract`, `scripts/fetch-tesseract.sh`, then `cargo test -p redactor-core --features tesseract`.

The installer: `scripts/build-app-windows.sh` (unsigned, so SmartScreen warns; built under your user folder, `roberto.exe` contains its paths, from Tesseract's sources: the script says so). Or download the one CI built: the pull request's checks ▸ Summary ▸ Artifacts.

From a Mac, a quick check that it still compiles for Windows (`rustup target add x86_64-pc-windows-msvc`; `llvm-rc` from Homebrew's `llvm`; without the Windows files to bundle, which aren't on a Mac):

```sh
TAURI_CONFIG='{"bundle":{"resources":null}}' PATH="$(brew --prefix llvm)/bin:$PATH" cargo check --workspace --target x86_64-pc-windows-msvc
```
