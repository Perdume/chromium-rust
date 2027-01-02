#!/usr/bin/env python3
"""Compare vendored Rust dependencies with pinned crates.io archives."""
import difflib
import hashlib
from pathlib import Path
import sys
import tarfile


PACKAGES = {
    "202a9a53d71ee689f532dc79e7ebc969a0f33c22718943166c4b552597ba5c78": (
        "stylo", "0.26.0",
        {"Cargo.toml", "font_face.rs", "stylesheets/supports_rule.rs", "servo/animation.rs"},
    ),
    "a719aaa395e5aeaee64bab0203490092c027ae0e9e5f174dfde85743340383d0": (
        "blitz-dom", "0.3.0-beta.8", {"src/net.rs", "src/stylo/dom.rs", "src/stylo/traversal.rs", "src/stylo/animations.rs", "assets/default.css", "src/node/serialize.rs", "src/node/element.rs", "src/document.rs", "src/resolved_style.rs", "src/node/node.rs"},
    ),
}


def main(archive):
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    if digest not in PACKAGES:
        raise SystemExit(f"Unexpected archive checksum {digest}")
    name, version, expected = PACKAGES[digest]
    prefix = f"{name}-{version}"
    root = Path(__file__).resolve().parents[1] / "vendor" / name
    tracked = {p.relative_to(root) for p in root.rglob("*") if p.is_file()}
    changes = set()
    same = 0
    with tarfile.open(archive) as source:
        for entry in source:
            if not entry.isfile():
                continue
            rel = Path(entry.name).relative_to(prefix)
            tracked.remove(rel)
            old = source.extractfile(entry).read()
            new = (root / rel).read_bytes()
            if old == new:
                same += 1
                continue
            changes.add(str(rel))
            sys.stdout.writelines(difflib.unified_diff(
                old.decode().splitlines(True), new.decode().splitlines(True),
                f"{prefix}/{rel}", f"vendor/{name}/{rel}"))
    if tracked or changes != expected:
        raise SystemExit(f"Unexpected changes {changes}, extra files {tracked}")
    print(f"{prefix} {same} unchanged files, {len(changes)} modified files")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        raise SystemExit("Usage: check-vendor.py ARCHIVE.crate [...]")
    for filename in sys.argv[1:]:
        main(Path(filename))
