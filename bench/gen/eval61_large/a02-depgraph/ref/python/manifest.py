import re

NAME = re.compile(r"[a-z0-9_-]+")


def valid(s):
    return NAME.fullmatch(s) is not None


def parse(text):
    g = {}
    for n, raw in enumerate(text.split("\n"), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        name, colon, rest = line.partition(":")
        if not colon:
            raise ValueError("line %d: bad line" % n)
        name = name.strip()
        if not valid(name):
            raise ValueError("line %d: bad name %s" % (n, name))
        if name in g:
            raise ValueError("line %d: duplicate package %s" % (n, name))
        deps = rest.split()
        for d in deps:
            if not valid(d):
                raise ValueError("line %d: bad name %s" % (n, d))
        g[name] = sorted(set(deps))
    return g
