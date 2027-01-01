#!/usr/bin/env python3
"""Extract the original concatenated DOMTimerTest scripts after hash verification."""
import ast
import hashlib
import re
import sys
from pathlib import Path

base = Path(__file__).resolve().parent
name = "third_party/blink/renderer/core/scheduler/dom_timer_test.cc"
source = (Path(sys.argv[1]) / name).read_bytes()
expected = hashlib.sha256(source).hexdigest() + "  " + name
if expected not in (base / "SHA256SUMS").read_text().splitlines():
    sys.exit("Unexpected Chromium source version")
text = source.decode()
out = base.parent / "script/tests/upstream"
out.mkdir(parents=True, exist_ok=True)
scripts = re.findall(r'const char\* const (kSet\w+ScriptText)\s*=((?:\s*"[^"]*")+);', text)
if len(scripts) != 4:
    sys.exit("Expected four timer fixtures")
for key, tokens in scripts:
    script = "".join(ast.literal_eval(t) for t in re.findall(r'"[^"]*"', tokens))
    (out / (key + ".js")).write_text(text.split("\n\n")[0] + "\n\n" + script + "\n")
