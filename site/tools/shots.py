"""Takes the website's pictures: Roberto's window with the made-up document of make_sample.py.

Starts its own development server (REDACTOR_NO_SAVED, another port) and photographs the page in
headless Chrome, never the screen. Build first: npm --prefix web run build, cargo build --release -p redactor-server

Run: uv run --no-project --with reportlab --with playwright python site/tools/shots.py
"""
import os, secrets, subprocess, sys, tempfile, time
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "site/img"
PORT, TOKEN = "4621", secrets.token_hex(24)
# The app's own window: a title bar with room for the buttons of a Mac window. Without the line of
# hints over the page, so that the pages of both pictures are in the same place.
IN_APP = """
  p.hint { display: none }
  header.in-app { padding-left: 88px !important; position: relative }
  header.in-app::before { content: ""; position: absolute; left: 20px; top: 50%; width: 12px; height: 12px; margin-top: -6px;
    border-radius: 50%; background: #ff5f57; box-shadow: 20px 0 #febc2e, 40px 0 #28c840 }
"""

with tempfile.TemporaryDirectory() as tmp:
    pdf = Path(tmp) / "Rental application.pdf"
    subprocess.run([sys.executable, str(ROOT / "site/tools/make_sample.py"), str(pdf)], check=True)
    server = subprocess.Popen([str(ROOT / "target/release/redactor")], stdout=subprocess.DEVNULL,
        env={**os.environ, "REDACTOR_NO_SAVED": "1", "REDACTOR_PORT": PORT, "REDACTOR_TOKEN": TOKEN})
    try:
        time.sleep(2)
        with sync_playwright() as p:
            b = p.chromium.launch(channel="chrome")
            page = b.new_page(viewport={"width": 1440, "height": 900}, device_scale_factor=1.5, color_scheme="light")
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
            def shoot(name):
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
            b.close()
    finally:
        server.terminate()
