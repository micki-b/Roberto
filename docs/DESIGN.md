# Roberto — Design

Called Redactor until 2026-11-30. The crates, the `REDACTOR_*` variables, the Keychain entry and the folder of the saved list keep that name, so that saved lists still load.

## Principles

1. **Remove, don't cover.** Text, pixels and shapes are deleted from the page description.
2. **Fail closed.** What can't be followed with certainty is an error. The page must be exported as a picture or left out; nothing is skipped silently.
3. **People decide.** Patterns, forms and AI only suggest. Uncertain matches block the export until decided.
4. **What is reviewed is what is exported.** Documents are cleaned on opening, before review.
5. **Nothing leaves the Mac.** The app listens on nothing (development: 127.0.0.1); no telemetry, no logs of content, no temporary files.

## Parts

| Part | Where | What |
|---|---|---|
| Engine | `crates/redactor-core` | All work on PDFs; no UI. Reads pages with Apple Vision on a Mac, Tesseract on Windows (`ocr.rs`) |
| API | `crates/redactor-server` | State in memory, API, the window's files. Also a server on 127.0.0.1, for development |
| App | `crates/roberto-app` | Tauri window; hands requests to the API inside the process |
| Window | `web` | React + Vite; knows nothing about PDFs |

## Pipeline

1. **Normalize** (`normalize.rs`): decrypt; draw form fields and visible comments into the page; rewrite each page; write a new file with pages only. Drops metadata, attachments, scripts, bookmarks, links, structure and alternative text, hidden layers, off-page text, JPEG EXIF, older revisions.
2. **Read** (`session.rs`): PDFium's characters with positions; words, bar codes and faces on pages with pictures or drawn letters: Vision on a Mac; on Windows Tesseract, rxing and Windows' face detector. Words Tesseract is unsure of make what is found in them `unsure`.
3. **Find** (`detect/`): exact terms, patterns, form labels, regions, optional local AI. What is found once is searched for in all documents, down to four letters or digits (those as `unsure`): the same length the result's check looks for, so that it doesn't stop at something never offered. Uncertain findings aren't spread, so accepting one can still make the check stop at the same text elsewhere; the message says what to do. `text.rs` gives each page several views (as drawn, as read, as recognized), because drawing order on forms isn't reading order.
4. **Review** in the window.
5. **Export** (`export.rs`): `rewrite.rs` removes letters, shapes and pixels; labels are drawn; `finish` writes a fresh file of reachable objects.
6. **Verify**: PDFium reopens the result. No text but labels inside redactions; accepted text nowhere else unless rejected on purpose; former picture pages recognized again; no forbidden parts; no accepted text in any string object.

Ordinary words (`detect/words.rs`) are never names by themselves: a printed heading under an empty box isn't a value, and a name's words are searched for only if they could be names. Words that are also names (An, Do, May) aren't on the list. Exact text the person types is always searched for as a whole. Check: blank IRS forms must yield only phone numbers, IRS addresses and pictures.

## The rewriter

Own content-stream interpreter (`lexer.rs`, `font.rs`, `rewrite.rs`). It computes every letter's place from font widths and drops letters inside redactions. PDFium, independent code, checks the result, so a wrong width shows up as a failed check.

- Gaps are rounded to ¼ em and omitted when nothing follows, so glyph spacing doesn't reveal the removed text's exact width. Replacement boxes are widened in 36 pt steps into free space.
- Forms (XObjects) are rewritten per use; pictures are redrawn by PDFium at their own resolution, erased and stored anew, masks included.
- A font used only for removed text isn't selected, so it isn't written.
- Refused (picture only): predefined CJK encodings, vertical text, fonts without widths, text in fill patterns or Type 3 letters, damaged content.

## Local AI

Optional. Loopback literal addresses only, no proxy, no redirects. **An address isn't proof**: LM Studio (LM Link) and Ollama (cloud models) forward requests to other machines. A model is used only if LM Studio's `listLoaded` (what `lms ps` shows) says it is loaded on this device, or Ollama lists it without a remote host; checked before every request. Other servers are refused. LM Studio is asked over its own WebSocket, on the same address the text goes to, because the App Store edition's sandbox doesn't allow running `lms`. That protocol isn't documented: if it changes, LM Studio is refused until Roberto follows. A failed or cut-off answer fails the whole search.

## App

`roberto://localhost` goes to the API's router in the process: no port. The page can't leave that address, of the Tauri commands it may use only those that drag and zoom the window by the title bar, which it draws itself, and the CSP is the server's. Saving asks with a panel. Closing or Quit asks if documents are open (quitting from the Dock doesn't). PDFium is in Frameworks, signed with the app; with the hardened runtime, no other library loads. In debug builds `ROBERTO_SCRIPT` runs a script in the window (`drive` in main.rs).

On Windows the address is `http://roberto.localhost` (WebView2's for the app's scheme), Windows draws the title bar (with the name, so the page's bar below has only Start over), and there is no menu bar: the window's ✕ closes (asking, as Quit does), F1 or the question mark opens Help, which ends with About and the support link. The page learns the system from the server (`redactor-os`) for its keys (Ctrl for ⌘) and wording (this PC, Credential Manager). The manifest (`windows/roberto.manifest`) sets UTF-8 as the code page, which Tesseract opens its data with. `tauri.windows.conf.json` puts `pdfium.dll` and `tessdata` next to `roberto.exe`. The saved list is in `%APPDATA%\Redactor`, its key in Credential Manager. WebView2's SmartScreen check is off (wry's default). The installer is NSIS, per user, without administrator (`scripts/build-app-windows.sh`), signed with Azure Artifact Signing on GitHub; uninstalling with "Delete the application data" also deletes the saved list and its key (`windows/hooks.nsh`).

Where Tesseract reads pages, Setup offers English and one of six more (`scan_language` in the settings, None: the system's); a change applies to PDFs added after it, as pages are read on opening. Vision reads all at once and offers no choice.

The App Store edition is the same app in the App Sandbox: files the person picks, and outgoing connections (the local AI). `app-store` builds the window's files in, in debug builds too, as the sandbox can't read `web/dist`. A sandboxed copy has its own saved list (its container) and its own Keychain entry, so that forgetting there can't delete the other copy's key.

Icon: `docs/icon-concepts/make-icon.py`; 16 and 32 px have their own drawing. It also draws the owl of the welcome screen (`web/public/roberto-owl.png`).

## Development server

Binds 127.0.0.1; needs a random token (put into the served page; by the proxy in development); checks Host and Origin; strict CSP, so the window can't contact anything else. Downloads have neutral names. Remembered settings are ChaCha20-Poly1305 encrypted, key in the Keychain (Credential Manager on Windows); off by default.

## Decisions

Taken 2026-11-30: own repository (private then, public now); permissive dependencies only (no PyMuPDF/MuPDF, AGPL); Mac first; amounts stay by default; labels are the default style. Taken 2026-12-01: a Windows version, released with the Mac's ([WINDOWS.md](WINDOWS.md)).

## Next

Apple Intelligence as an alternative model; OCR layer on redacted scans.

## Found

Rows select like a Mac list (Command, Shift, ⌘A, Esc, or their checkboxes); the bar above changes the whole selection, a row's own buttons only that row. Only what is listed can be selected, and another tab or a search clears it: nothing out of sight changes. Order is by type and text, never by state, so deciding doesn't move rows. Undo gives each place its own earlier state back, unless it was decided anew since. Keep for several asks first if SSNs, bank or card numbers are among them; a double-click on Keep mustn't answer. The list follows clicks on the page (framed, not selected), and the page doesn't scroll for them.

## Status bar and help

The status bar shows the version, the edition (App Store, GitHub or Windows) and counts only. The search time is the engine's, for the last finished search; reading documents, which happens on opening, isn't in it. Help is a dialog in the page (`Help.tsx`); the app's Help menu opens it with an event. Keep it in step with the README. The support page (`support.rs`, `Help.tsx`) is the one address the app opens, in the browser; the window itself never leaves its own page. The app makes its own About panel call there, as Tauri's can't hold a link.

## Exact-text fields

SSNs (and anything written like one under another type) show as dots in the fields, in Found, in tooltips and in check messages. Found shows one only while its button is held; the page itself still shows it. Masked with CSS, not `type=password`, so that browsers don't offer to save the number with synced passwords; the password type is the fallback where CSS can't. Labels and tooltips must not repeat the value. Settings are sent whole and in order, and searches wait for them, so an edit can't be lost to a quick next click.
