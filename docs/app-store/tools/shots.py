"""Takes the pictures of the website (into its sources' img/ folder, kept outside this repository),
or (--store) of the Mac App Store: Roberto's window with the made-up document of make_sample.py.

Starts its own development server (REDACTOR_NO_SAVED, another port) and photographs the page in
a headless browser, never the screen; the store's in WebKit, which the app's window uses. Build first: npm --prefix web run build, cargo build --release -p redactor-server
(for --store with --features app-store: the status bar names the edition).

Run: uv run --no-project --with reportlab --with pillow --with playwright python docs/app-store/tools/shots.py <website img folder> | --store
"""
import base64, io, os, secrets, subprocess, sys, tempfile, time
from pathlib import Path
from PIL import Image
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[3]
STORE = sys.argv[1:] == ["--store"]
if STORE:
    OUT = ROOT / "docs/app-store/screenshots"
    OUT.mkdir(parents=True, exist_ok=True)
elif len(sys.argv) == 2 and Path(sys.argv[1]).is_dir():
    OUT = Path(sys.argv[1])
else:
    raise SystemExit("Usage: shots.py <the website's img folder> | --store")
PORT, TOKEN = "4621", secrets.token_hex(24)
TITLES = {
    "review": ("1-review", "Finds what’s private. You decide."),
    "result": ("2-result", "Removed, not just covered up"),
    "text": ("3-text", "See what an AI model would see"),
}
# The app's own window: a title bar with room for the buttons of a Mac window. The website's
# without the line of hints over the page, so that the pages of both pictures are in the same place.
IN_APP = ("" if STORE else "  p.hint { display: none }") + """
  header.in-app { padding-left: 88px !important; position: relative }
  header.in-app::before { content: ""; position: absolute; left: 20px; top: 50%; width: 12px; height: 12px; margin-top: -6px;
    border-radius: 50%; background: #ff5f57; box-shadow: 20px 0 #febc2e, 40px 0 #28c840 }
"""

with tempfile.TemporaryDirectory() as tmp:
    pdf = Path(tmp) / "Rental application.pdf"
    subprocess.run([sys.executable, str(Path(__file__).with_name("make_sample.py")), str(pdf)], check=True)
    server = subprocess.Popen([str(ROOT / "target/release/redactor")], stdout=subprocess.DEVNULL,
        env={**os.environ, "REDACTOR_NO_SAVED": "1", "REDACTOR_PORT": PORT, "REDACTOR_TOKEN": TOKEN})
    try:
        time.sleep(2)
        with sync_playwright() as p:
            b = p.webkit.launch() if STORE else p.chromium.launch(channel="chrome")
            page = b.new_page(viewport={"width": 1440, "height": 900}, device_scale_factor=2 if STORE else 1.5, color_scheme="light")
            def as_app(route):
                r = route.fetch()
                route.fulfill(response=r, body=r.text().replace('name="redactor-app" content="no"', 'name="redactor-app" content="yes"'))
            page.route(f"http://127.0.0.1:{PORT}/", as_app)
            page.goto(f"http://127.0.0.1:{PORT}/")
            page.add_style_tag(content=IN_APP)
            def api(method, path, body=None):
                return page.evaluate("""async ([m, p, b, t]) => { const r = await fetch('/api' + p, { method: m, body: b && JSON.stringify(b),
                    headers: { 'x-redactor-token': t, ...(b && { 'content-type': 'application/json' }) } });
                    if (!r.ok) throw new Error(await r.text()); return r.headers.get('content-type')?.includes('json') ? r.json() : null }""", [method, path, body, TOKEN])
            def until(ok):
                for _ in range(200):
                    s = api("GET", "/state")
                    if ok(s): return s
                    time.sleep(.2)
                raise SystemExit("timeout")
            page.set_input_files("input[type=file]", str(pdf))
            s = until(lambda s: s["docs"] and s["docs"][0]["ready"])
            api("PUT", "/settings", {**s["settings"], "terms": [
                {"kind": "person", "text": "Jordan Q Sample"}, {"kind": "employer", "text": "Harbor Pilot Services LLC"}]})
            time.sleep(3)
            api("POST", "/scan")
            s = until(lambda s: not s["job"] and s["scannedOnce"])
            api("POST", "/matches/state", {"ids": [m["id"] for m in s["matches"]], "state": "accepted"})
            time.sleep(4)
            def frame(name, title):
                """A window on teal with a line about it, 2880 x 1800 without transparency."""
                window = base64.b64encode(page.screenshot()).decode()
                font = "https://fonts.googleapis.com/css2?family=Bricolage+Grotesque:opsz,wght@12..96,800&display=swap"
                f = b.new_page(viewport={"width": 1440, "height": 900}, device_scale_factor=2)
                f.set_content(f"""<link rel=stylesheet href="{font}"><body style="margin:0;height:900px;overflow:hidden;text-align:center;
                  background:linear-gradient(160deg,#0b6670,#063c43);color:#fff"><h1 style="margin:0;padding:42px 0 0;font:800 50px/1.1 'Bricolage Grotesque';
                  letter-spacing:-.03em">{title}</h1><img src="data:image/png;base64,{window}" style="width:1200px;margin-top:34px;border-radius:12px;
                  box-shadow:0 30px 80px -20px #000b"></body>""")
                f.wait_for_load_state("networkidle"); f.evaluate("document.fonts.ready"); time.sleep(.5)
                png = f.screenshot(); f.close()
                # The App Store refuses pictures with an alpha channel.
                Image.open(io.BytesIO(png)).convert("RGB").save(OUT / f"{name}.png", optimize=True)
            def shoot(name):
                if STORE:
                    return frame(*TITLES[name])
                for scheme in ("light", "dark"):
                    page.emulate_media(color_scheme=scheme); time.sleep(.8)
                    page.screenshot(path=str(OUT / f"{name}-{scheme}.png"))
            shoot("review")
            page.locator("button.big", has_text="Redact").click()
            until(lambda s: not s["job"] and s["exports"])
            time.sleep(4)
            shoot("result")
            page.get_by_text("Text a model sees").first.click(); time.sleep(1.5)
            shoot("text")
            if STORE:
                # Black stripes, in the dark.
                api("PUT", "/settings", {**api("GET", "/state")["settings"], "style": "stripe"})
                time.sleep(3)
                page.locator("button.big", has_text="Redact").click()
                until(lambda s: not s["job"] and s["exports"] and s["exports"][0]["current"])
                page.emulate_media(color_scheme="dark"); time.sleep(4)
                frame("4-stripes", "Labels, one word or black stripes")
            b.close()
    finally:
        server.terminate()
