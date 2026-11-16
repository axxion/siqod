import sys

import blocks
from inline import escape, render


def html(b):
    kind = b[0]
    if kind == "heading":
        return "<h%d>%s</h%d>" % (b[1], render(b[2]), b[1])
    if kind == "para":
        return "<p>%s</p>" % render("\n".join(b[1]))
    if kind == "items":
        tag = "ol" if b[1] else "ul"
        return "<%s>\n%s</%s>" % (tag, "".join("<li>%s</li>\n" % render(t) for t in b[2]), tag)
    if kind == "code":
        return "<pre><code>%s</code></pre>" % "".join(escape(l) + "\n" for l in b[1])
    return "<hr>"


def main():
    try:
        with open(sys.argv[1], encoding="utf-8") as f:
            text = f.read()
    except OSError:
        print("cannot read " + sys.argv[1])
        return
    for b in blocks.parse(text):
        print(html(b))


main()
