#!/usr/bin/env node
// Builds rupertlibrarian.com/roberto into target/site/. macOS only: images are
// resized with `sips`. The look is Rupert's site's, in teal (site/style.css).
//
// - {{head}}, {{header}} and {{footer}} come from site/_*.html; privacy/ is
//   PRIVACY.md, so that the site always says what the repository says.
// - {{version}} is the latest *published* release's: the download links name
//   its file. ROBERTO_SITE_VERSION builds without asking GitHub.
// - Windows is offered only if that release has its installer: then
//   {{#windows}}…{{/windows}} stays and {{^windows}}…{{/windows}} goes (the
//   other way round without it), and {{computer}} is "computer", not "Mac".
//   With ROBERTO_SITE_VERSION, ROBERTO_SITE_WINDOWS=1 says it has.
// - Pictures: site/tools/shots.py, with a made-up document.
//
// The build stops if anything is left unfilled, or if a page links to a page,
// picture or download that isn't there.
//
// Usage: node scripts/build-site.mjs
//        node scripts/build-site.mjs --upload   (over SSH, only into …/roberto)
//
// Uploading needs RUPERT_SITE_DEPLOY=user@host:folder, as Rupert's site does
// (kept out of the repository), and its key (RUPERT_SITE_KEY, default
// ~/.ssh/rupertlibrarian_bluehost). It writes only into that folder's
// "roberto" folder, adds and replaces files, and deletes nothing.

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const site = join(root, "site");
const out = join(root, "target", "site");
const BASE = "/roberto";
const read = (p) => readFileSync(join(site, p), "utf8");
const problems = [];

function fail(message) {
  console.error(message);
  process.exit(1);
}

// MARK: - Version

async function publishedRelease() {
  const set = process.env.ROBERTO_SITE_VERSION;
  if (set) return { version: set, files: null };
  try {
    const res = await fetch("https://api.github.com/repos/micki-b/Roberto/releases/latest", {
      headers: { Accept: "application/vnd.github+json" },
    });
    if (!res.ok) throw new Error(`GitHub answered ${res.status}`);
    const release = await res.json();
    if (!/^v\d+\.\d+\.\d+$/.test(release.tag_name)) throw new Error(`unexpected tag ${release.tag_name}`);
    return { version: release.tag_name.slice(1), files: release.assets.map((a) => a.name) };
  } catch (e) {
    return fail(`Couldn't find the latest published release (${e.message}). Set ROBERTO_SITE_VERSION=x.y.z to build anyway.`);
  }
}
const { version, files } = await publishedRelease();
const windows = files ? files.includes(`Roberto_${version}_x64-setup.exe`) : process.env.ROBERTO_SITE_WINDOWS === "1";

// MARK: - Pages

/** As much Markdown as PRIVACY.md uses; anything else stops the build. */
function markdown(text) {
  const escape = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  const inline = (s) =>
    escape(s)
      .replace(/`([^`]+)`/g, "<code>$1</code>")
      .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
      .replace(/\*([^*]+)\*/g, "<em>$1</em>")
      .replace(/\[([^\]]+)\]\((https:[^)\s"]+)\)/g, '<a href="$2">$1</a>');
  return text
    .trim()
    .split(/\n{2,}/)
    .map((block) => {
      const heading = block.match(/^(#{1,3}) (.+)$/);
      if (heading) return `<h${heading[1].length}>${inline(heading[2])}</h${heading[1].length}>`;
      const lines = block.split("\n");
      if (lines.every((l) => l.startsWith("- "))) return `<ul>${lines.map((l) => `<li>${inline(l.slice(2))}</li>`).join("\n")}</ul>`;
      if (/^([#>|]|\d+\. |- |```)/m.test(block)) problems.push(`PRIVACY.md: can't render "${lines[0].slice(0, 40)}"`);
      return `<p>${inline(block)}</p>`;
    })
    .join("\n");
}

// Addresses change with the contents, so that browsers never pair a new page
// with an old, cached stylesheet.
const stamp = (file) => createHash("sha256").update(read(file)).digest("hex").slice(0, 10);

function page(dest, template, { path, current, title, description, privacy = "" }) {
  let text = read(template)
    .replace("{{head}}", () => read("_head.html").trim())
    .replace("{{header}}", () => read("_header.html").trim().replace(`data-page="${current}"`, `data-page="${current}" aria-current="page"`))
    .replace("{{footer}}", () => read("_footer.html").trim())
    .replace("{{privacy}}", () => privacy)
    .replaceAll("{{title}}", title)
    .replaceAll("{{description}}", description)
    .replaceAll("{{path}}", path)
    .replaceAll("{{version}}", version)
    .replace(/\{\{([#^])windows\}\}([\s\S]*?)\{\{\/windows\}\}/g, (_, kind, inside) => ((kind === "#") === windows ? inside : ""))
    .replaceAll("{{computer}}", windows ? "computer" : "Mac");
  for (const f of ["style.css", "home.js"]) text = text.replaceAll(`"${BASE}/${f}"`, `"${BASE}/${f}?v=${stamp(f)}"`);
  const left = text.match(/\{\{[^}]*\}\}/g);
  if (left) problems.push(`${dest}: unfilled ${[...new Set(left)].join(", ")}`);
  write(dest, text);
}

function write(rel, text) {
  const dest = join(out, rel);
  mkdirSync(dirname(dest), { recursive: true });
  writeFileSync(dest, text);
}

/** Copies an image, scaled so that its longest side is `max` pixels. */
function image(src, rel, max) {
  const dest = join(out, rel);
  mkdirSync(dirname(dest), { recursive: true });
  if (max) execFileSync("sips", ["-Z", String(max), join(root, src), "--out", dest], { stdio: "ignore" });
  else copyFileSync(join(root, src), dest);
}

rmSync(out, { recursive: true, force: true });
page("index.html", "index.html", {
  path: "/", current: "home", title: "Roberto, private information out of your PDFs",
  description: "Roberto removes private information from PDFs before you share, print or upload them. Removed, not covered up, and nothing leaves your {{computer}}. Free and open source.",
});
page("support/index.html", "support.html", {
  path: "/support/", current: "support", title: "Roberto support", description: "Help with Roberto, and how to report a problem without private information.",
});
page("privacy/index.html", "privacy.template.html", {
  path: "/privacy/", current: "privacy", title: "Roberto privacy policy",
  description: "Roberto collects nothing about you, and your documents stay on your {{computer}}.",
  privacy: markdown(readFileSync(join(root, "PRIVACY.md"), "utf8")),
});
write("style.css", read("style.css"));
write("home.js", read("home.js"));
for (const f of readdirSync(join(site, "img")).filter((f) => f.endsWith(".png"))) image(`site/img/${f}`, `img/${f}`);
image("web/public/roberto-owl.png", "img/owl.png");
image("site/icon.png", "img/icon.png", 512);
image("site/icon.png", "apple-touch-icon.png", 180);
image("crates/roberto-app/icons/32x32.png", "favicon.png");

// MARK: - Checks

for (const file of readdirSync(out, { recursive: true }).filter((f) => f.endsWith(".html"))) {
  const html = readFileSync(join(out, file), "utf8");
  for (const [, ref] of html.matchAll(/(?:href|src|srcset)="(\/[^"#?]*)/g)) {
    if (!ref.startsWith(`${BASE}/`)) {
      problems.push(`${file}: ${ref} isn't under ${BASE}/`);
      continue;
    }
    const path = ref.slice(BASE.length);
    if (!existsSync(join(out, path.endsWith("/") ? `${path}index.html` : path))) problems.push(`${file}: links to ${ref}, which isn't there`);
  }
  for (const [, name] of html.matchAll(/releases\/latest\/download\/([^"#?]+)/g))
    if (files && !files.includes(name)) problems.push(`${file}: links to ${name}, which isn't in release v${version}`);
}
if (problems.length) fail(`The site has problems:\n  ${problems.join("\n  ")}`);
console.log(`Built ${out} for ${version}, ${windows ? "Mac and Windows" : "Mac only"}`);

// MARK: - Upload

if (process.argv.includes("--upload")) {
  const match = process.env.RUPERT_SITE_DEPLOY?.match(/^([^@\s]+@[^:\s]+):(.+)$/);
  if (!match) fail("Set RUPERT_SITE_DEPLOY=user@host:folder to upload.");
  const [, host, folder] = match;
  if (/['"\\$`\s;&|<>()]/.test(folder) || host.startsWith("-")) fail("RUPERT_SITE_DEPLOY can't contain quotes, spaces or shell characters.");
  const key = process.env.RUPERT_SITE_KEY ?? join(homedir(), ".ssh", "rupertlibrarian_bluehost");
  // Only in Rupert's site: its stylesheet must be there.
  const remote = [
    `cd ${folder}`,
    "test -f index.html -a -f style.css",
    "mkdir -p roberto",
    "cd roberto",
    "tar -xf - --no-same-owner",
    "find . -type d -exec chmod 755 {} +",
    "find . -type f -exec chmod 644 {} +",
  ].join(" && ");
  const tar = execFileSync("tar", ["--no-xattrs", "-C", out, "-cf", "-", "."], {
    env: { ...process.env, COPYFILE_DISABLE: "1" }, maxBuffer: 1 << 28,
  });
  execFileSync("ssh", ["-i", key, "-o", "IdentitiesOnly=yes", "-o", "BatchMode=yes", host, remote], {
    input: tar, stdio: ["pipe", "inherit", "inherit"],
  });
  console.log("Uploaded to https://rupertlibrarian.com/roberto/");
}
