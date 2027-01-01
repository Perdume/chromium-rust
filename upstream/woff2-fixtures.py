"""Recreate the WOFF2 test files with FontTools 4.61.1 and Brotli 1.1.0."""
from pathlib import Path

from fontTools.ttLib.woff2 import compress

root = Path(__file__).resolve().parents[1] / "script" / "tests"
out = root / "woff2"
out.mkdir(exist_ok=True)
for name, source, transform in [
    ("CanvasTest", "fonts/CanvasTest.ttf", {"glyf", "loca"}),
    ("CanvasTest-raw", "fonts/CanvasTest.ttf", set()),
    ("Ahem-metrics", "fonts/Ahem.ttf", {"glyf", "loca", "hmtx"}),
    ("Rochester", "css/css-font-loading/resources/Rochester.otf", set()),
]:
    compress(root / "upstream" / source, out / f"{name}.woff2", transform)
