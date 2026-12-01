# Releasing Roberto

The steps below are for the GitHub release. A Mac App Store edition is being prepared: it is the same app in the App Sandbox (`tauri.appstore.conf.json`, `AppStore.entitlements`); the `app-store` feature builds the window's files in. It can't be packaged or submitted yet.

To try it on this Mac, sandboxed, as "Roberto Test" (its own container and Keychain entry; needs an "Apple Development" certificate):

```sh
scripts/build-app-store.sh --test     # then open "target/debug/bundle/macos/Roberto Test.app"
```

1. Set `version` in `Cargo.toml` (`[workspace.package]`; the app takes it from there), run `cargo check` so that `Cargo.lock` follows, and date the version in `CHANGELOG.md`.
2. If dependencies changed: `python3 scripts/third-party-notices.py`.
3. Commit, then `git tag v1.0.0 && git push origin v1.0.0`.
4. The **Release** workflow runs the tests on Apple silicon and Intel, builds a universal app, signs and notarizes the app and its disk image, and creates a **draft** release.
5. Download the disk image from the draft, install it, try it, then **Publish**.

## Secrets

Repository ▸ Settings ▸ Environments ▸ `release` (limit it to tags `v*`) ▸ Environment secrets. The same values as Rupert's, but GitHub doesn't show them, so they have to be entered again.

| Name | What |
|---|---|
| `APPLE_CERTIFICATE` | The "Developer ID Application" certificate with its private key, exported from Keychain Access as `.p12`, then `base64 -i cert.p12 \| pbcopy` |
| `APPLE_CERTIFICATE_PASSWORD` | The password chosen when exporting it |
| `APPLE_SIGNING_IDENTITY` | `Developer ID Application: <name> (<team id>)`, as `security find-identity -v -p codesigning` shows it |
| `APPLE_API_ISSUER` | App Store Connect ▸ Users and Access ▸ Integrations ▸ App Store Connect API: the Issuer ID |
| `APPLE_API_KEY` | The key's Key ID (role: Developer) |
| `APPLE_API_KEY_P8` | The contents of `AuthKey_<Key ID>.p8` (it can be downloaded only once) |

## On this Mac

Without GitHub, with the certificate in the login keychain:

```sh
APPLE_API_KEY=<Key ID> APPLE_API_ISSUER=<Issuer ID> APPLE_API_KEY_PATH=<path>/AuthKey_<Key ID>.p8 \
  scripts/build-app.sh --notarize
```

It ends with macOS's own verdict: both must say `accepted` and `source=Notarized Developer ID`.
