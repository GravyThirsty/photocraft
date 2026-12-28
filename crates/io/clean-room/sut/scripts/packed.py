"""Print the image references and the packed `*Effector` settings. Usage: python -I -X utf8 packed.py file.sut"""
import sqlite3, struct, sys

db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro&immutable=1", uri=True)
rows = db.execute("select * from Variant")
cols = [d[0] for d in rows.description]


def reference(b):
    """One image reference: every field is checked against the length of the data."""
    head, count, entry = struct.unpack(">3I", b[:12])
    p, out = 12, [head, count, entry]
    for kind in ("text", "u32", "text", "u32", "text", "u32"):
        (n,) = struct.unpack(">I", b[p:p + 4])
        p += 4
        if kind == "text":
            out.append(b[p:p + n].decode("utf-16-le"))
            p += n
        else:
            out.append(n)
    assert p == len(b) == head + count * entry, (p, len(b))
    return out


for row in rows:
    v = dict(zip(cols, row))
    print("VARIANT", v["VariantID"])
    for k in ("TextureImage", "BrushPatternImageArray"):
        print(" ", k, reference(v[k]))
    for k in cols:
        b = v[k]
        if not k.endswith("Effector") or not isinstance(b, bytes):
            continue
        w = struct.unpack(">11i", b[:44])
        curves, p = [], 44
        for size in w[8:10]:
            if size:
                h, count, step = struct.unpack(">3i", b[p:p + 12])
                assert (h, step, 12 + 16 * count) == (12, 16, size), k
                curves.append([struct.unpack(">2d", b[p + 12 + i * 16:p + 28 + i * 16]) for i in range(count)])
            p += size
        assert p == len(b), k
        print(" ", k, w, [[(round(x, 3), round(y, 3)) for x, y in c] for c in curves])
for r in db.execute("select _PW_ID, OriginalPath, CatalogPath, length(FileData) from MaterialFile"):
    print(r)
