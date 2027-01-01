#!/usr/bin/env python3
"""Compare the vendored style engine with its pinned crates.io archive."""
import difflib
import hashlib
from pathlib import Path
import sys
import tarfile


def main(archive):
    digest = "202a9a53d71ee689f532dc79e7ebc969a0f33c22718943166c4b552597ba5c78"
    if hashlib.sha256(archive.read_bytes()).hexdigest() != digest:
        raise SystemExit("Stylo archive checksum mismatch")
    root = Path(__file__).resolve().parents[1] / "vendor/stylo"
    tracked = {p.relative_to(root) for p in root.rglob("*") if p.is_file()}
    changes = set()
    same = 0
    with tarfile.open(archive) as source:
        for entry in source:
            if not entry.isfile():
                continue
            rel = Path(entry.name).relative_to("stylo-0.26.0")
            tracked.remove(rel)
            old = source.extractfile(entry).read()
            new = (root / rel).read_bytes()
            if old == new:
                same += 1
                continue
            changes.add(str(rel))
            sys.stdout.writelines(difflib.unified_diff(
                old.decode().splitlines(True), new.decode().splitlines(True),
                "stylo-0.26.0/" + str(rel), "vendor/stylo/" + str(rel)))
    if tracked or changes != {"Cargo.toml", "font_face.rs", "stylesheets/supports_rule.rs"}:
        raise SystemExit(f"Unexpected changes {changes}, extra files {tracked}")
    print(f"{same} unchanged files, {len(changes)} modified files")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
