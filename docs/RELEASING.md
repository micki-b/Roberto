# Releasing Roberto

## GitHub

1. Set `version` in `Cargo.toml` (`[workspace.package]`; the app takes it from there), run `cargo check` so that `Cargo.lock` follows, and date the version in `CHANGELOG.md`, with the same changes in `docs/app-store/listing.md`.
2. If dependencies changed: `python3 scripts/third-party-notices.py`.
3. Commit, then `git tag v1.0.0 && git push origin v1.0.0`.
4. The **Release** workflow runs the tests on Apple silicon and Intel, builds a universal app, signs and notarizes the app and its disk image, and creates a **draft** release.
5. Download the disk image from the draft, install it, try it, then **Publish**.
6. Upload the website: `node scripts/build-site.mjs --upload`. It links the latest *published* release. It goes to https://rupertlibrarian.com/roberto and needs `RUPERT_SITE_DEPLOY`, as Rupert's site does.

### Secrets

Repository ▸ Settings ▸ Environments ▸ `release` (limit it to tags `v*`) ▸ Environment secrets. The same values as Rupert's, but GitHub doesn't show them, so they have to be entered again.

| Name | What |
|---|---|
| `APPLE_CERTIFICATE` | The "Developer ID Application" certificate with its private key, exported from Keychain Access as `.p12`, then `base64 -i cert.p12 \| pbcopy` |
| `APPLE_CERTIFICATE_PASSWORD` | The password chosen when exporting it |
| `APPLE_SIGNING_IDENTITY` | `Developer ID Application: <name> (<team id>)`, as `security find-identity -v -p codesigning` shows it |
| `APPLE_API_ISSUER` | App Store Connect ▸ Users and Access ▸ Integrations ▸ App Store Connect API: the Issuer ID |
| `APPLE_API_KEY` | The key's Key ID (role: Developer) |
| `APPLE_API_KEY_P8` | The contents of `AuthKey_<Key ID>.p8` (it can be downloaded only once) |

### On this Mac

Without GitHub, with the certificate in the login keychain:

```sh
APPLE_API_KEY=<Key ID> APPLE_API_ISSUER=<Issuer ID> APPLE_API_KEY_PATH=<path>/AuthKey_<Key ID>.p8 \
  scripts/build-app.sh --notarize
```

It ends with macOS's own verdict: both must say `accepted` and `source=Notarized Developer ID`.

## Windows

In progress ([WINDOWS.md](WINDOWS.md)): the Release workflow doesn't build for Windows yet. `scripts/build-app-windows.sh` builds the installer in Git Bash on a PC, unsigned there; signed only on GitHub, with Azure Artifact Signing (`scripts/windows-sign.ps1`), once the `release` environment has the Azure settings.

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

It ends with `target/app-store/Roberto-<version>-<build>.pkg`: universal, signed, with a new build number. Upload it with Apple's **Transporter** app. Then choose the build on the version page, copy the texts from listing.md and upload `docs/app-store/screenshots` (after changes to the window: `site/tools/shots.py --store`). `--rehearse` builds the same without a profile, to check the build only.
