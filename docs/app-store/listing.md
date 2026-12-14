# App Store listing (Mac)

Texts for the Mac App Store edition, English (U.S.). Character limits in brackets. Keep them in step with the app.

## App information

- **Name** [30]: `Roberto - Undercover Agent`
- **Bundle ID:** `io.github.micki-b.roberto`
- **SKU:** `roberto-mac`
- **Primary category:** Productivity. **Secondary:** Business.
- **Price:** Free. No in-app purchases.
- **Copyright:** © 2026 Micki Braun
- **Support URL:** https://rupertlibrarian.com/roberto/support/
- **Marketing URL:** https://rupertlibrarian.com/roberto/
- **Privacy policy URL:** https://rupertlibrarian.com/roberto/privacy/

## Screenshots

`screenshots/`, in the order of their numbers (2880 × 1800, without alpha), of a made-up document. Made by `docs/app-store/tools/shots.py --store`.

## Subtitle [30]

Remove private info from PDFs

## Promotional text [170]

Share a tax return or statement without sharing who you are. Roberto finds private information in your PDFs and removes it, not just covers it, all on your Mac.

## Description [4000]

Roberto removes private information from PDFs, so you can share, print or upload them. The text itself is deleted, not just covered by a black box. Everything happens on your Mac, and your originals are never changed.

FIND WHAT'S PRIVATE
• Type your own text: names are found in their other spellings, and numbers with other separators or partly hidden.
• Choose types: names, addresses, Social Security and tax numbers, birth dates, phone numbers, email addresses, bank and card numbers, license and passport numbers, employers, tax preparers, bar codes, signatures, pictures and more.
• Works with typed and scanned PDFs. Text in scans is recognized on your Mac.
• Open several documents together: what is found in one is searched for in all.

YOU DECIDE
• Review every match on the page and in a list. Uncertain ones must be decided before you can redact.
• Click to redact or keep, change many at once, and undo.
• Draw a box over anything that was missed.

REPLACE IT YOUR WAY
• Numbered labels such as {PERSON_1} and {SSN_2}, so the document still makes sense. The same person or number gets the same label in all open documents.
• Or one word, {REDACTED}, or a black stripe.
• For the strictest result, export pages as pictures.

CHECKED BEFORE YOU SAVE
• Metadata, attachments, scripts, bookmarks, links, hidden layers and earlier versions of the file are left out.
• Roberto opens each result again and checks it. A file that fails can't be saved.
• "Text a model sees" shows what an AI or a search tool could read in the result.

PRIVATE BY DESIGN
• No account, no analytics, no ads. Roberto never connects to the internet.
• Documents are held in memory only.
• Remembering your list is optional: it is stored encrypted, with the key in your Keychain.

OPTIONAL LOCAL AI
If you run LM Studio or Ollama with a model on your Mac, Roberto can also look for names, organizations and addresses, and follow rules in your own words, such as "all children's names". Roberto works without it. Both are separate apps, not included.

GOOD TO KNOW
No search finds everything: read the result before you share it. Without the local AI, a name that is in no labeled form box is found only if you type it. Dollar amounts stay unless you ask for them.

Roberto is open source (MIT license).

## Keywords [100]

redact,redaction,PDF,privacy,SSN,tax return,anonymize,black out,sensitive,scan,metadata,personal

## What's new [4000]

One section per version, newest first. App Store Connect has no such field for an app's first version; it is used from the first update on.

### 0.1.2

• The bar at the bottom says whether this is the App Store or the GitHub version.
• ⌘+ and ⌘− zoom the pages. Double-click the zoom percentage to fit the width.
• A link to the support page, in the Help menu, in About Roberto and in the help.
• About Roberto says what Roberto does.

### 0.1.1

• “Remember these settings” and “Export this page as a picture” can be turned on and off again.
• Short names found in one place are now offered for review wherever they are.
• LM Studio works without its “lms” tool.
• Help explains how to set up the local AI, and what to do if a result fails the check.

### 0.1.0

The first release: finds and removes private information in PDFs, typed or scanned, and checks every result.

## App privacy

Data Not Collected.

## Age rating

All answers "None" / "No". Expected result: 4+.

## Export compliance

App Store Connect asks, because `ITSAppUsesNonExemptEncryption` isn't set: the answer is the developer's. The facts: besides what macOS has, Roberto contains implementations of standard algorithms only, none of its own design. ChaCha20-Poly1305 encrypts the optional saved list on this Mac; the PDF libraries open password-protected PDFs. It doesn't encrypt messages or connections, and the source is public. For standard algorithms that aren't Apple's, Apple may ask for a French encryption declaration if the app is offered in France.

## Notes for Apple Review [4000]

Sign-in required: no (untick it). Attachment: `Rental application.pdf`, made by `uv run --no-project --with reportlab python docs/app-store/tools/make_sample.py "target/app-store/Rental application.pdf"`. The contact's details are entered in App Store Connect, not here.

```text
Roberto removes private information from PDF files so that they can be shared. No account or sign-in is needed, and there are no purchases.

HOW TO TRY IT
A sample PDF is attached. Everyone and everything in it is made up.
1. Click "Add PDFs…" and choose the sample, or drop it on the window.
2. Click "Search" at the bottom left. Matches are marked on the page and listed on the right.
3. Open "To decide" on the right. Choose "Redact" or "Keep" for each uncertain match listed there.
4. Click "Redact" at the bottom right. Roberto opens the result again, checks it and shows it.
5. Click "Save redacted-1.pdf…" and choose a place. The original isn't changed.
Optional: type a name under "Exact text", choose another style under "Replace with", or click "Draw boxes" to cover an area by hand. Help is in the Help menu (Command-?).

OPTIONAL LOCAL AI
Roberto is complete without this, and it is off by default. If the user runs LM Studio or Ollama (separate apps, not included) on the same Mac, Roberto can ask that model to point out more names. It is not needed for review.

ENTITLEMENTS
- App Sandbox.
- User-selected files, read and write: opens the PDFs the user picks and saves results where the user chooses.
- Outgoing network connections: used only for the optional local AI. Roberto accepts only literal loopback addresses (127.0.0.0/8 and ::1), without proxies or redirects, and only models that the server reports as running on this Mac. Roberto makes no internet connections, so it has no analytics, no ads and no update check. It doesn't listen for connections.

PRIVACY AND DATA
Open documents are kept in memory only. "Remember these settings" is off by default; if turned on, the user's list of text to redact and choices are stored encrypted in the app's container, with the key in the Keychain. Turning it off deletes them.

OTHER
The window is drawn with a web view that shows only files inside the app. Text in scans is recognized with Apple's Vision framework. PDFium, included and signed with the app, displays PDFs; no code is downloaded. Roberto is open source (MIT): https://github.com/micki-b/Roberto
```
