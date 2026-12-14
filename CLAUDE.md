# CLAUDE.md

Roberto (formerly Redactor; crates and variables keep that name) removes private information from PDFs. Read docs/DESIGN.md first. Public, MIT: nothing personal in the repository or its history.

- **Never open, read or run on real documents**: you are an online model. Use the made-up files from scripts/make_fixtures.py. Don't ask for real returns.
- **Start every test copy of the server or app with `REDACTOR_NO_SAVED=1`** (run the app's binary directly; `open` drops the variable), the server on a port other than 4517, and never stop the person's own copy. Without it, the server loads their saved list, and any screenshot or API call shows it to you.
- Removal must fail closed. If the rewriter can't follow something, return `Error::Unsupported`; never guess or skip.
- Detection suggests; only people accept. New uncertain findings are `unsure`.
- No network access except the checked local AI (`detect/ai.rs`). Don't loosen its checks. No document text in logs or errors that leave the window.
- Test box detection on each document **alone**: findings spread across open documents, which hides misses.
- After engine changes: `cargo test` (needs scripts/fetch-pdfium.sh and the fixtures). `cargo run --release --example find -- file.pdf` shows what is found. Windows reads pages with Tesseract: on a Mac, `cargo test -p redactor-core --features tesseract` (`brew install tesseract`, scripts/fetch-tesseract.sh).
- App: `scripts/build-app.sh` (universal; releases: docs/RELEASING.md; after dependency changes `python3 scripts/third-party-notices.py`); sandboxed, for the App Store: `scripts/build-app-store.sh --test`; to test, `cargo build -p roberto-app` and `ROBERTO_SCRIPT` (see main.rs). Screenshots: that window only, never the screen.
- Window: `npm --prefix web run build`, or `node scripts/dev.mjs` for live reload. Release builds embed web/dist.
- App Store texts: `docs/app-store/listing.md`. Keep it up to date: a change people can notice updates the description and promotional text where needed, and adds to "What's new" for the version in `CHANGELOG.md`. Respect the character limits.
- Windows version in progress: docs/WINDOWS.md (plan, status, building on a PC).
- Website (rupertlibrarian.com/roberto): its sources and build are in a separate, private repository, not here. Its pictures come from `docs/app-store/tools/shots.py <its img folder>`, made-up document only. Keep its claims in step with the published release.
