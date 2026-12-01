# Roberto privacy policy

*Last updated: November 30, 2026*

Roberto is a free, open-source Mac app that removes private information from PDFs, made by Micki Braun.

- **Roberto collects nothing about you.** No accounts, no analytics, no crash reports, no update checks. It never connects to the internet.
- **Your documents stay on your Mac.** They are held in memory while open. Originals are never changed; results are written only where you save them.
- **Local AI is optional and off by default.** If you turn it on, or write rules in your own words, page text is sent to the AI server you run on the same Mac (LM Studio or Ollama). Roberto accepts only addresses of this Mac and only models that the server says run on it, and checks before every request. What that server does with the text is up to it.
- **Remembering settings is optional and off by default.** If you turn it on, your list of text to redact and your choices are stored encrypted in `~/Library/Application Support/Redactor` (in a sandboxed copy, such as one from the Mac App Store, in the same folder inside the app's own container), with the key in your Keychain. The two kinds of copies don't share them. Turn it off to delete them.
- **The results are your responsibility.** Roberto removes what was found and accepted, and checks that. No search finds everything: read a result before you share it.

Questions: open an issue on [GitHub](https://github.com/micki-b/Roberto/issues), without private information.
