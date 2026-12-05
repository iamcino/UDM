import os, sys
ROOT = sys.argv[1]  # crates/gui
DIRS = ["ui", "vendor/cino-ui", "assets"]
TEXT_EXT = {".slint", ".md", ".json", ".txt", ".svg"}
h = 14695981039346656037
P = 1099511628211
M = (1 << 64) - 1
def feed(b):
    global h
    for x in b:
        h = ((h ^ x) * P) & M
files = []
for d in DIRS:
    base = os.path.join(ROOT, d)
    for dp, dns, fns in os.walk(base):
        dns.sort()
        for fn in sorted(fns):
            full = os.path.join(dp, fn)
            rel = os.path.relpath(full, ROOT).replace(os.sep, "/")
            files.append((rel, full))
files.sort(key=lambda t: t[0])
for rel, full in files:
    feed(rel.encode("utf-8"))
    feed(b"\x00")
    data = open(full, "rb").read()
    if os.path.splitext(rel)[1].lower() in TEXT_EXT:
        data = data.replace(b"\r\n", b"\n")
    feed(data)
    feed(b"\x00")
print("%016x" % h)
