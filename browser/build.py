"""Build Matinee's existing desktop BenUI for the shared browser backend."""
from pathlib import Path
import importlib.util
import os
import sys

ROOT = Path(__file__).resolve().parent.parent
BACKEND = Path(os.environ.get("BENUI_RETAINED", ROOT.parent / "benos/benlang/browser"))
spec = importlib.util.spec_from_file_location("benui_retained_build", BACKEND / "build.py")
backend = importlib.util.module_from_spec(spec)
spec.loader.exec_module(backend)
destination = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else ROOT / "web"
backend.application(ROOT / "ui", destination, ROOT / "browser/native.mjs", "Matinee")
# Use the BenUI icon names and theme fallbacks, including dynamically chosen
# states and the app's symbolic glyph variants.
import re
import json
import shutil
sources = "\n".join(p.read_text() for p in (ROOT / "ui").glob("*.benui"))
names = set(re.findall(r"[A-Za-z0-9_-]+", sources))
icons = json.loads((destination / "icons.json").read_text())
used = {key: value for key, value in icons.items() if key in names or key.removesuffix("-symbolic") in names}
files = set(used.values())
for icon in (destination / "icons").glob("*.svg"):
    if icon.name not in files:
        icon.unlink()
(destination / "icons.json").write_text(json.dumps(used))
for asset in ["icon.svg","manifest.webmanifest"]:
    source = ROOT / "web" / asset
    if source.resolve() != (destination / asset).resolve():
        shutil.copyfile(source,destination / asset)
index = destination / "index.html"
index.write_text(index.read_text().replace("</head>", '<link rel="icon" href="/icon.svg"><link rel="manifest" href="/manifest.webmanifest"></head>'))
print(f"Built Matinee from desktop BenUI in {destination}")
