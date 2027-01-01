"""Compatibility command for earlier shared preview builds."""
from pathlib import Path
import runpy
import sys

if len(sys.argv) == 1:
    sys.argv.append(str(Path(__file__).resolve().parent.parent / "out/shared-web-preview"))
runpy.run_path(str(Path(__file__).with_name("build.py")), run_name="__main__")
