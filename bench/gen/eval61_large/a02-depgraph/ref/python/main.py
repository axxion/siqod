import sys

import graph
import manifest


def run(text, cmd, arg):
    try:
        g = manifest.parse(text)
    except ValueError as e:
        return ["error: %s" % e]
    m = graph.missing(g)
    if m:
        return ["error: missing package %s needed by %s" % m]
    if cmd == "check":
        c = graph.find_cycle(g, sorted(g))
        return ["error: cycle: " + " -> ".join(c)] if c else ["ok %d packages" % len(g)]
    if arg not in g:
        return ["error: unknown package " + arg]
    if cmd == "install":
        c = graph.find_cycle(g, [arg])
        return ["error: cycle: " + " -> ".join(c)] if c else graph.install_order(g, arg)
    if cmd == "rdeps":
        return graph.rdeps(g, arg)
    return ["error: unknown command " + cmd]


def main():
    try:
        with open(sys.argv[1], encoding="utf-8") as f:
            text = f.read()
    except OSError:
        print("cannot read " + sys.argv[1])
        return
    arg = sys.argv[3] if len(sys.argv) > 3 else ""
    for line in run(text, sys.argv[2] if len(sys.argv) > 2 else "", arg):
        print(line)


main()
