"""Print every table, column and value of a brush file. Usage: python -I -X utf8 tables.py file.sut"""
import sqlite3, sys

db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro&immutable=1", uri=True)
print(open(sys.argv[1], "rb").read(16))
for p in ("page_size", "encoding", "page_count", "freelist_count"):
    print(p, db.execute(f"pragma {p}").fetchone()[0])
for name, sql in db.execute("select name, sql from sqlite_master where type='table'").fetchall():
    rows = db.execute(f'select * from "{name}"')
    cols = [d[0] for d in rows.description]
    print(f"\n== {name}: {sql}")
    for row in rows:
        print(" --")
        for k, v in zip(cols, row):
            print("  ", k, "=", f"blob {len(v)}: {v[:48].hex()}" if isinstance(v, bytes) else repr(v)[:200])
