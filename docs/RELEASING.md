# Releasing Roberto

## GitHub

1. Set `version` in `Cargo.toml` (`[workspace.package]`; the app takes it from there), run `cargo check` so that `Cargo.lock` follows, and give "Unreleased" the version in `CHANGELOG.md` (with the date) and in `docs/app-store/listing.md`.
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

## Mac App Store

Being prepared: it can't be packaged or submitted yet. The same app in the App Sandbox (`crates/roberto-app/tauri.appstore.conf.json`, `AppStore.entitlements`), its texts in [app-store/listing.md](app-store/listing.md).

To try it on this Mac as "Roberto Test" (own container, saved list and Keychain entry; needs an "Apple Development" certificate):

```sh
scripts/build-app-store.sh --test     # then open "target/debug/bundle/macos/Roberto Test.app"
```

Check there what automatic tests don't: Add PDFs… and dropping files, saving one result and all, remembering settings across a restart and forgetting them, and the local AI, also that it refuses a model on another machine (LM Link).
