"""Build collection fixtures with FontTools 4.61.1 and Brotli 1.1.0."""
from pathlib import Path
from struct import pack

import brotli
from fontTools.ttLib import TTCollection, TTFont
from fontTools.ttLib.woff2 import WOFF2Reader, pack255UShort

root = Path(__file__).resolve().parents[1] / "script" / "tests"
out = root / "collections"
out.mkdir(exist_ok=True)


def collection(name, version, files):
    """Keep the input transforms. Indices address a shared table directory."""
    entries = []
    faces = []
    stream = bytearray()
    for filename in files:
        with (root / "woff2" / (filename + ".woff2")).open("rb") as fp:
            reader = WOFF2Reader(fp)
        tags = list(reader.tables)
        if "glyf" in tags:
            tags.remove("loca")
            tags.insert(tags.index("glyf") + 1, "loca")
        indices = []
        for tag in tags:
            entry = reader.tables[tag]
            reader.transformBuffer.seek(entry.offset)
            indices.append(len(entries))
            stream.extend(reader.transformBuffer.read(entry.length))
            entries.append(entry)
        faces.append((reader.sfntVersion.encode("latin-1"), indices))
    # Reuse the first face's tables, including glyphs and location data.
    faces.append(faces[0])
    directory = bytearray().join(t.toString() for t in entries)
    directory += pack(">I", version) + pack255UShort(len(faces))
    size = 12 + 4 * len(faces) + (12 if version == 0x20000 else 0)
    for flavor, indices in faces:
        directory += pack255UShort(len(indices)) + flavor
        directory += b"".join(pack255UShort(i) for i in reversed(indices))
        size += 12 + 16 * len(indices)
    size += sum((t.origLength + 3) & ~3 for t in entries)
    compressed = brotli.compress(bytes(stream), mode=brotli.MODE_FONT)
    length = (48 + len(directory) + len(compressed) + 3) & ~3
    header = pack(">4s4sIHHII", b"wOF2", b"ttcf", length, len(entries), 0,
                  size, len(compressed)) + bytes(24)
    (out / name).write_bytes((header + directory + compressed).ljust(length, b"\0"))


raw = TTCollection()
raw.fonts = [TTFont(root / "upstream/fonts" / (n + ".ttf"), recalcTimestamp=False)
             for n in ["Ahem", "CanvasTest", "CanvasTest-ascent256"]]
raw.save(out / "Ahem-first.ttc")
collection("Ahem-first.woff2", 0x10000, ["Ahem-metrics", "CanvasTest"])
collection("Canvas-first.woff2", 0x20000, ["CanvasTest-raw", "Ahem-metrics"])
