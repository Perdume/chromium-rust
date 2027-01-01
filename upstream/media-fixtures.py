#!/usr/bin/env python3
"""Extract whole Blink MediaQueryEvaluator test groups with their window sizes."""
import ast
import hashlib
import json
from pathlib import Path
import re
import sys

base = Path(__file__).resolve().parent
source = "third_party/blink/renderer/core/css/media_query_evaluator_test.cc"
data = (Path(sys.argv[1]) / source).read_bytes()
if hashlib.sha256(data).hexdigest() + "  " + source not in (base / "SHA256SUMS").read_text().splitlines():
    sys.exit("Unexpected Blink reference")
text = data.decode()
groups = []
for name, width, height in [
    ("g_screen_test_cases", 500, 500),
    ("g_viewport_test_cases", 500, 500),
    ("g_float_viewport_test_cases", 600.5, 700.125),
    ("g_float_non_friendly_viewport_test_cases", 821, 821),
    ("g_update_with_fast_device_test_cases", 500, 500),
    ("CSSMediaQueries4", 500, 500),
    ("GeneralEnclosed", 500, 500),
]:
    start = name + "[] = {" if name.startswith("g_") else "TEST(MediaQueryEvaluatorTest, " + name + ")"
    body = text.split(start, 1)[1].split("};", 1)[0]
    rows = re.findall(r'\{("(?:[^"\\]|\\.)*"),\s*(true|false)\}', body)
    if not rows or len(rows) != body.count('{"'):
        sys.exit("Missing case in " + name)
    groups.extend([width, height, ast.literal_eval(s), value == "true"] for s, value in rows)
    print(name, len(rows))
target = base.parent / "tests/upstream/media.json"
target.write_text("[\n" + ",\n".join("  " + json.dumps(row) for row in groups) + "\n]\n")
print("total", len(groups))
