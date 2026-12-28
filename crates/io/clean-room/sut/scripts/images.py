"""List what each embedded image holds. Usage: python -I -X utf8 images.py file.sut

Prints names, sizes, chunk headers and checksums. It writes nothing and does not decode the images."""
import collections, io, math, sqlite3, struct, sys, tarfile, zlib


def entropy(b):
    n = collections.Counter(b)
    return -sum(v / len(b) * math.log2(v / len(b)) for v in n.values()) if b else 0


db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro&immutable=1", uri=True)
for i, data in db.execute("select _PW_ID, FileData from MaterialFile"):
    print("IMAGE", i)
    tar = tarfile.open(fileobj=io.BytesIO(data))
    for m in tar:
        if not m.isfile():
            continue
        b = tar.extractfile(m).read()
        print(" ", m.name, len(b), b[:12].hex())
        if b[1:4] == b"PNG":
            print("    IHDR", struct.unpack(">IIBBBBB", b[16:29]))
        elif b[:1] == b"\x89":
            p = 8
            while p + 12 <= len(b):
                (n,) = struct.unpack("<I", b[p:p + 4])
                kind, body = b[p + 4:p + 8], b[p + 8:p + 8 + n]
                (crc,) = struct.unpack("<I", b[p + 8 + n:p + 12 + n])
                print("   ", kind, n, "crc ok" if crc == zlib.crc32(kind + body) else "crc differs", "entropy %.2f" % entropy(body), body[:16].hex())
                p += 12 + n
