# Roberto

Rupert's undercover cousin removes private information from PDFs so they can be shared, for example tax returns used to evaluate online AI models. The text itself is removed, not covered up, and replaced with numbered labels (`{PERSON_1}`, `{SSN_2}`), `{REDACTED}`, or a black stripe.

Everything happens on your computer. Documents are held in memory only; originals are never changed.

Free and open source, MIT license. [Privacy](PRIVACY.md)

## Install

From [Releases](https://github.com/micki-b/Roberto/releases):

- **Mac:** the disk image (`_universal.dmg`). Open it and drag Roberto to Applications. macOS 13 or later, Apple silicon or Intel.
- **Windows** (from 0.1.2): the installer (`_x64-setup.exe`). It installs for you alone, without administrator rights; uninstall it in Settings ▸ Apps. Windows 10 22H2 or 11, x64.

Roberto doesn't look for updates: it never connects to the internet.

## Build the Mac app

```sh
scripts/build-app.sh
```

Needs Rust (`rustup target add aarch64-apple-darwin x86_64-apple-darwin`) and Node. The app is in `target/universal-apple-darwin/release/bundle/macos`, the disk image next to it in `dmg`. Signed if there's a Developer ID. Releases, and the sandboxed edition being prepared for the Mac App Store: [docs/RELEASING.md](docs/RELEASING.md).

## Build the Windows app

In Git Bash on Windows, with Rust (MSVC), Visual Studio's C++ tools and Node:

```sh
scripts/build-app-windows.sh
```

The first time builds Tesseract, which takes a while. The installer is in `target/release/bundle/nsis`, unsigned: only releases are signed. More in [docs/WINDOWS.md](docs/WINDOWS.md).

## Run it in a browser

```sh
scripts/fetch-pdfium.sh                       # once
npm --prefix web ci && npm --prefix web run build
cargo run --release -p redactor-server        # then open http://127.0.0.1:4517
```

For work on the window, with live reload: `node scripts/dev.mjs`, then open http://127.0.0.1:5173.

## Use

1. **Add PDFs**, typed or scanned. Labels are shared by all open documents.
2. **Choose what goes:** exact text (names are found in all their spellings; entries can be edited in place, and SSNs show as dots here and in Found), types, rules in your own words (need the [local AI](#local-ai)), and boxes drawn on the page.
3. **Search**, then review. Amber matches need a decision, also text of four letters found elsewhere, too. On the page, click a match to redact or keep it, Shift-click to keep it, and Control-Shift-drag to redact an area.
4. **Redact.** The result is opened again and checked; a file that fails can't be saved, and the message says what is still where.
5. **Look through the result** and "Text a model sees" before sharing.

## Local AI

Optional, off by default: a model in [LM Studio](https://lmstudio.ai) (usually `http://127.0.0.1:1234`) or [Ollama](https://ollama.com) (usually `http://127.0.0.1:11434`) also looks for names, organizations and addresses, and follows rules in your own words. Only addresses of this computer are accepted, and only models that the server says run on it, checked before every request: both programs can pass requests on to other machines. LM Studio's `lms` tool isn't needed.

## Limits

- It removes what was found and accepted. What is found once is searched for in all open documents, but **a name that is in no labeled box is found only if you type it or use the local AI**, and no search is perfect. Read the result.
- Dollar amounts stay. Someone who has the original, or the same figures, could recognize the return.
- Where a replacement is followed by text placed separately on the same line, that text's position can still hint at the original's length. Pages exported as pictures have the same hint.
- Fonts keep the letters the document uses somewhere, though not which text they spelled.
- Signatures on scans are only guessed at; draw a box if one is missed.
- Scans are read by Apple Vision on a Mac and by Tesseract on Windows, in English and one more language (German, French, Spanish, Italian, Portuguese or Dutch; chosen under Documents). Tesseract doesn't read handwriting.

## Test

```sh
uv run --no-project --with reportlab --with pypdf --with pillow --with fpdf2 --with cryptography python scripts/make_fixtures.py
cargo test
```

Test files are made up. **Never put real documents in this folder**, or in an issue: issues are public.

## License

[MIT](LICENSE). Included components: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
