"""Makes a .pub file fit to be a test file: python strip.py saved.pub bare.pub

Publisher puts the author's name, a picture of the first page and the path a file was saved to into
every file. This keeps only the streams Pubcraft reads and blanks the path.
"""

import re
import struct
import sys

FREE, END, FAT = 0xFFFFFFFF, 0xFFFFFFFE, 0xFFFFFFFD


def streams(data):
    """The streams of a compound file, by path."""
    sector = 1 << struct.unpack_from("<H", data, 30)[0]
    small = 1 << struct.unpack_from("<H", data, 32)[0]
    first, _, cut, small_fat = struct.unpack_from("<IIII", data, 48)
    get = lambda n: data[(n + 1) * sector : (n + 2) * sector]
    words = lambda b: struct.unpack(f"<{len(b) // 4}I", b)
    fat = [w for n in struct.unpack_from("<109I", data, 76) if n < FAT for w in words(get(n))]

    def chain(n, table=None, part=get):
        out = b""
        while n < FAT:
            out += part(n)
            n = (table or fat)[n]
        return out

    entries = chain(first)
    minor = words(chain(small_fat))
    root = chain(struct.unpack_from("<I", entries, 116)[0])
    found = {}

    def walk(i, path):
        if i == FREE:
            return
        e = entries[i * 128 : i * 128 + 128]
        name = path + e[: max(struct.unpack_from("<H", e, 64)[0] - 2, 0)].decode("utf-16le")
        left, right, child = struct.unpack_from("<III", e, 68)
        start, size = struct.unpack_from("<II", e, 116)
        if e[66] == 2:
            whole = chain(start) if size >= cut else chain(start, minor, lambda n: root[n * small : (n + 1) * small])
            found[name] = whole[:size]
        walk(left, path)
        walk(right, path)
        walk(child, name + "/")

    walk(struct.unpack_from("<I", entries, 76)[0], "")
    return found


def compound(kept):
    """A compound file with the four streams. Each is made long enough to need no small sectors."""
    body, fat, place = b"", [], {}
    for name, d in kept.items():
        size = max(len(d), 4096)
        count = -(-size // 512)
        place[name] = (len(fat), size)
        body += d.ljust(count * 512, b"\0")
        fat += [*range(len(fat) + 1, len(fat) + count), END]

    def entry(name, kind, left=FREE, right=FREE, child=FREE, at=(0, 0)):
        n = name.encode("utf-16le")
        head = n.ljust(64, b"\0") + struct.pack("<HBB", len(n) + 2, kind, 1) + struct.pack("<III", left, right, child)
        return head.ljust(116, b"\0") + struct.pack("<III", *at, 0)

    folder = [
        entry("Root Entry", 5, child=1, at=(END, 0)),
        entry("Escher", 1, left=2, right=3, child=4),
        entry("Quill", 1, child=6),
        entry("Contents", 2, at=place["Contents"]),
        entry("EscherStm", 2, right=5, at=place["Escher/EscherStm"]),
        entry("EscherDelayStm", 2, at=place["Escher/EscherDelayStm"]),
        entry("QuillSub", 1, child=7),
        entry("CONTENTS", 2, at=place["Quill/QuillSub/CONTENTS"]),
    ]
    start = len(fat)
    body += b"".join(folder)
    fat += [start + 1, END]
    tables = 1
    while (len(fat) + tables) * 4 > tables * 512:
        tables += 1
    own = list(range(len(fat), len(fat) + tables))
    fat += [FAT] * tables
    body += struct.pack(f"<{len(fat)}I", *fat).ljust(tables * 512, b"\xff")
    head = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1" + bytes(16) + struct.pack("<HHHHH", 0x3E, 3, 0xFFFE, 9, 6) + bytes(6)
    head += struct.pack("<IIIIIIIII", 0, tables, start, 0, 4096, END, 0, END, 0)
    head += struct.pack("<109I", *own, *[FREE] * (109 - tables))
    return head + body


with open(sys.argv[1], "rb") as f:
    all_streams = streams(f.read())
keep = {n: all_streams[n] for n in ("Contents", "Quill/QuillSub/CONTENTS", "Escher/EscherStm", "Escher/EscherDelayStm")}
path = rb"(?:[A-Z]\x00:\x00\\\x00)(?:[\x20-\x7e]\x00)*?\.\x00p\x00u\x00b\x00"
keep["Contents"] = re.sub(path, lambda m: b"-\0" * (len(m[0]) // 2), keep["Contents"])
with open(sys.argv[2], "wb") as f:
    f.write(compound(keep))
