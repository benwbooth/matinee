"""Build Matinee's existing desktop QML for the shared browser backend."""
from pathlib import Path
import importlib.util
import os
import sys

ROOT = Path(__file__).resolve().parent.parent
BACKEND = Path(os.environ.get("BENUI_RETAINED", ROOT.parent / "benos/benlang/browser"))
spec = importlib.util.spec_from_file_location("benui_retained_build", BACKEND / "build.py")
backend = importlib.util.module_from_spec(spec)
spec.loader.exec_module(backend)
destination = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else ROOT / "out/shared-web-preview"
backend.application(ROOT / "qml", destination, ROOT / "browser/native.mjs", "Matinee")
print(f"Matinee shared QML preview: {destination}")
