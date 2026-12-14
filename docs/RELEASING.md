# Releasing Roberto

## GitHub

1. Set `version` in `Cargo.toml` (`[workspace.package]`; the app takes it from there), run `cargo check` so that `Cargo.lock` follows, and date the version in `CHANGELOG.md`, with the same changes in `docs/app-store/listing.md`.
2. If dependencies changed: `python3 scripts/third-party-notices.py`.
3. Check that the `release` environment has its secrets and variables (`gh secret list --env release`, `gh variable list --env release`). Commit, then `git tag v1.0.0 && git push origin v1.0.0`.
4. The **Release** workflow runs the tests on Apple silicon, Intel and Windows, then builds:
   - for the Mac a universal app, signed and notarized with its disk image;
   - for Windows the installer, signed with Azure Artifact Signing, every signature checked (below).

   It creates a **draft** release with what was built and `SHA256SUMS.txt`. If one system failed, the notes say so. Fix the cause, then Actions ▸ the run ▸ **Re-run failed jobs**: the publish job finds the release, draft or already published, adds the new file, rewrites `SHA256SUMS.txt` and the "not built here" line, and stops if a file differs from the release's copy (it never replaces one people may have downloaded). If it can't be built there, build it locally (Mac: "On this Mac" below) and add it, with new checksums:
   ```sh
   gh release download v1.0.0 -p '*.dmg' -p '*.exe' -D dist   # what the draft has
   cp <the local file> dist/ && (cd dist && shasum -a 256 *.dmg *.exe > SHA256SUMS.txt)
   gh release upload v1.0.0 dist/* --clobber
   ```
5. Check that the draft has both the `.dmg` and the `.exe`. Download each, install it, try it (Windows on the PC), then **Publish**. The website links `releases/latest/download/<file>`, so a published release without one of them breaks that link.
6. Update the website (https://rupertlibrarian.com/roberto). It's built and published from a separate, private repository, after the release is published: its download links name the latest *published* release's files (Windows only once that release has the installer), and its build stops if a linked file isn't in that release.

### Secrets

Repository ▸ Settings ▸ Environments ▸ `release` (limit it to tags `v*`) ▸ Environment secrets. The same values as Rupert's, but GitHub doesn't show them, so they have to be entered again.

| Name | What |
|---|---|
| `APPLE_CERTIFICATE` | The "Developer ID Application" certificate with its private key, exported from Keychain Access as `.p12`, then `base64 -i cert.p12 \| pbcopy` |
| `APPLE_CERTIFICATE_PASSWORD` | The password chosen when exporting it |
| `APPLE_SIGNING_IDENTITY` | `Developer ID Application: <name> (<team id>)`, as `security find-identity -v -p codesigning` shows it |
| `APPLE_API_ISSUER` | App Store Connect ▸ Users and Access ▸ Integrations ▸ App Store Connect API: the Issuer ID |
| `APPLE_API_KEY` | The key's Key ID (role: Developer) |
| `APPLE_API_KEY_P8` | The contents of `AuthKey_<Key ID>.p8` (it can be downloaded only once): `gh secret set APPLE_API_KEY_P8 --env release < AuthKey_<Key ID>.p8`. Notarization fails with `invalidP8` if it holds anything else |

### On this Mac

Without GitHub, with the certificate in the login keychain:

```sh
APPLE_API_KEY=<Key ID> APPLE_API_ISSUER=<Issuer ID> APPLE_API_KEY_PATH=<path>/AuthKey_<Key ID>.p8 \
  scripts/build-app.sh --notarize
```

It ends with macOS's own verdict: both must say `accepted` and `source=Notarized Developer ID`.

## Windows

The Release workflow's `windows` job builds Tesseract anew (no caches in a release), fetches Microsoft's SignTool plug-in (`Microsoft.ArtifactSigning.Client`, pinned and checked against NuGet's hash) and runs `scripts/build-app-windows.sh`. That signs `pdfium.dll`, then Tauri signs `roberto.exe`, the uninstaller and the installer with `scripts/windows-sign.ps1`, and `scripts/windows-verify.ps1` fails the job unless the installer and the programs in it are validly signed and timestamped. Sign-in has no password: each signature fetches a fresh GitHub OIDC token, which Azure trusts through a federated credential for exactly this repository's `release` environment.

On a PC, `scripts/build-app-windows.sh` builds the same installer unsigned (SmartScreen warns), for trying. CI keeps one of each pull request for a week (artifact `windows-installer-unsigned`).

### Once

The same Azure Artifact Signing account, certificate profile and app registration as Rupert (names and endpoint in Rupert's `docs/RELEASING.md`, "Windows signing"). Only the trust for this repository is new.

1. **GitHub:** Settings ▸ Environments ▸ `release` ▸ Deployment branches and tags ▸ **Selected branches and tags** ▸ add the tag rule `v*`. Azure trusts every run in that environment, so no branch may use it.
2. **Azure** ([portal](https://portal.azure.com)) ▸ Microsoft Entra ID ▸ App registrations ▸ the app Rupert signs with ▸ Certificates & secrets ▸ **Federated credentials** ▸ Add credential: scenario "Other issuer", issuer `https://token.actions.githubusercontent.com`, subject `repo:micki-b@163963902/Roberto@1478993970:environment:release` (GitHub's format with IDs, which this repository uses), name `roberto-release`, audience `api://AzureADTokenExchange`.
3. **GitHub:** environment `release` ▸ secrets `AZURE_CLIENT_ID` (the app's Application (client) ID) and `AZURE_TENANT_ID` (Directory (tenant) ID), and variables `AZURE_SIGNING_ENDPOINT`, `AZURE_SIGNING_ACCOUNT`, `AZURE_SIGNING_PROFILE`, all with Rupert's values.

SmartScreen can warn for a while after the first signed release, until signed downloads have built reputation. Windows shows the certificate's name as the publisher.

### Third-party notices

`THIRD_PARTY_NOTICES.md` covers both apps. The Windows libraries' licenses come from `scripts/vcpkg/licenses`, copied from a build: `scripts/fetch-tesseract.sh` fails if a build differs (other libraries, versions or texts), and CI then keeps what it built (artifact `tesseract-licenses`) to copy from.

## Mac App Store

The same app in the App Sandbox (`crates/roberto-app/tauri.appstore.conf.json`, `AppStore.entitlements`). Texts, answers and notes for the review: [app-store/listing.md](app-store/listing.md).

### To try it

On this Mac as "Roberto Test" (own container, saved list and Keychain entry; needs an "Apple Development" certificate):

```sh
scripts/build-app-store.sh --test     # then open "target/debug/bundle/macos/Roberto Test.app"
```

Check there what automatic tests don't: Add PDFs… and dropping files, saving one result and all, remembering settings across a restart and forgetting them, and the local AI, also that it refuses a model on another machine (LM Link).

### Once

1. **App ID and record:** register `io.github.micki-b.roberto` (no capabilities), then App Store Connect ▸ Apps ▸ + ▸ New App (listing.md has the details).
2. **Certificates:** "Apple Distribution" and "Mac Installer Distribution" (in Keychain Access "3rd Party Mac Developer Installer"), the same as Rupert's.
3. **Provisioning profile:** developer.apple.com ▸ Certificates, Identifiers & Profiles ▸ Profiles ▸ + ▸ Distribution ▸ **Mac App Store Connect** ▸ App ID `io.github.micki-b.roberto` ▸ the Apple Distribution certificate ▸ name it "Roberto Mac App Store" ▸ Generate ▸ Download. Rupert's doesn't fit; the script refuses it.

### Every version

Use the commit that is tagged for GitHub.

```sh
ROBERTO_MAS_PROFILE=<path>/Roberto_Mac_App_Store.provisionprofile scripts/build-app-store.sh
```

It ends with `target/app-store/Roberto-<version>-<build>.pkg`: universal, signed, with a new build number. Upload it with Apple's **Transporter** app. Then choose the build on the version page, copy the texts from listing.md and upload `docs/app-store/screenshots` (after changes to the window: `docs/app-store/tools/shots.py --store`). `--rehearse` builds the same without a profile, to check the build only.
