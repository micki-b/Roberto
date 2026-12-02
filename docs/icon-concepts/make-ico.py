"""Makes the Windows icon from the Mac one: python make-ico.py

Run on a Mac (iconutil) after make-icon.py has changed icon.icns. Needs Pillow:
  uv run --no-project --with pillow python docs/icon-concepts/make-ico.py
16 and 32 px keep their own drawing (24 px is made from it); larger sizes
come from the full one."""
import os, subprocess, tempfile
from PIL import Image

ICONS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../crates/roberto-app/icons")
with tempfile.TemporaryDirectory() as tmp:
    sets = os.path.join(tmp, "roberto.iconset")
    subprocess.run(["iconutil", "-c", "iconset", os.path.join(ICONS, "icon.icns"), "-o", sets], check=True)
    get = lambda n: Image.open(os.path.join(sets, n)).convert("RGBA")
    small, full = get("icon_32x32.png"), get("icon_256x256.png")
    frames = [get("icon_16x16.png"), small.resize((24, 24), Image.LANCZOS), small]
    frames += [full.resize((s, s), Image.LANCZOS) for s in (48, 64, 128)] + [full]
    frames[-1].save(os.path.join(ICONS, "icon.ico"), sizes=[f.size for f in frames], append_images=frames[:-1])
