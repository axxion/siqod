import os
import sys


def checksum(s):
    h = 0
    for b in s.encode("utf-8"):
        h = (h * 31 + b) % 65521
    return "%04x" % h


def record(op, key, val):
    body = "%s\t%s\t%s" % (op, key, val)
    return "%s\t%s\n" % (body, checksum(body))


def parse_record(line):
    f = line.split("\t")
    if len(f) != 4 or f[0] not in ("S", "D") or not f[1]:
        return None
    if checksum("\t".join(f[:3])) != f[3]:
        return None
    return f[0], f[1], f[2]


def load(path):
    db = {}
    if not os.path.exists(path):
        return db
    with open(path, "rb") as f:
        data = f.read()
    end = data.rfind(b"\n") + 1
    valid = 0
    for line in data[:end].split(b"\n")[:-1]:
        try:
            rec = parse_record(line.decode("utf-8"))
        except UnicodeDecodeError:
            rec = None
        if rec is None:
            break
        op, k, v = rec
        if op == "S":
            db[k] = v
        else:
            db.pop(k, None)
        valid += len(line) + 1
    if valid < len(data):
        with open(path, "wb") as f:
            f.write(data[:valid])
    return db


def append(path, text):
    with open(path, "ab") as f:
        f.write(text.encode("utf-8"))


def main():
    path = sys.argv[1]
    db = load(path)
    with open(sys.argv[2], encoding="utf-8", newline="") as f:
        script = f.read()
    for line in script.split("\n"):
        line = line.rstrip("\r")
        if not line:
            continue
        parts = line.split(" ")
        cmd = parts[0]
        key = parts[1] if len(parts) > 1 else ""
        if cmd == "SET" and key:
            val = " ".join(parts[2:])
            append(path, record("S", key, val))
            db[key] = val
            print("OK")
        elif cmd == "GET" and key and len(parts) == 2:
            print(db.get(key, "(nil)"))
        elif cmd == "DEL" and key and len(parts) == 2:
            if key in db:
                append(path, record("D", key, ""))
                del db[key]
                print(1)
            else:
                print(0)
        elif cmd == "COMPACT" and len(parts) == 1:
            with open(path, "wb") as f:
                f.write("".join(record("S", k, db[k]) for k in sorted(db)).encode("utf-8"))
            print("compacted %d" % len(db))
        elif cmd == "DUMP" and len(parts) == 1:
            for k in sorted(db):
                print("%s=%s" % (k, db[k]))
            print("(%d keys)" % len(db))
        else:
            print("ERR bad command")


main()
