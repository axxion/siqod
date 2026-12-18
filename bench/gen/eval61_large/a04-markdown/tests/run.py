import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *


def go(text):
    with Workdir() as w:
        p = w.file("in.md", text)
        return run_ok([p])


@test("headings")
def t1():
    check_eq(
        go("# One\n## Two  \n###### Six\n####### seven\n#nospace\n#\n"),
        "<h1>One</h1>\n<h2>Two</h2>\n<h6>Six</h6>\n<p>####### seven\n#nospace\n#</p>",
    )


@test("paragraphs: lines joined with newline, blank line separates")
def t2():
    check_eq(
        go("first line\n  second line  \n\n\n\nnext para\n"),
        "<p>first line\nsecond line</p>\n<p>next para</p>",
    )


@test("lists: kinds, grouping, switching")
def t3():
    check_eq(
        go("- a\n* b\n- c\n1. one\n2. two\n10. ten\n\n- x\n\n- y\n"),
        "<ul>\n<li>a</li>\n<li>b</li>\n<li>c</li>\n</ul>\n<ol>\n<li>one</li>\n<li>two</li>\n<li>ten</li>\n</ol>\n"
        "<ul>\n<li>x</li>\n</ul>\n<ul>\n<li>y</li>\n</ul>",
    )


@test("code fences keep text verbatim and escaped")
def t4():
    check_eq(
        go("before\n```python\nx = a < b && c > d\n    # **not bold** `x`\n\n```\nafter\n"),
        "<p>before</p>\n<pre><code>x = a &lt; b &amp;&amp; c &gt; d\n    # **not bold** `x`\n\n</code></pre>\n<p>after</p>",
    )
    check_eq(go("```\nunclosed\n# not a heading\n"), "<pre><code>unclosed\n# not a heading\n</code></pre>")


@test("rules and block interruption")
def t5():
    check_eq(
        go("text\n---\n# H\n- item\nmore\n----\n--\n"),
        "<p>text</p>\n<hr>\n<h1>H</h1>\n<ul>\n<li>item</li>\n</ul>\n<p>more</p>\n<hr>\n<p>--</p>",
    )
    check_eq(go("para\n- not interrupted? yes\n"), "<p>para</p>\n<ul>\n<li>not interrupted? yes</li>\n</ul>")


@test("inline: emphasis, strong, code")
def t6():
    check_eq(
        go("a *b* c **d** e `f` g\n**bold `code` and *em* here**\n"),
        "<p>a <em>b</em> c <strong>d</strong> e <code>f</code> g\n"
        "<strong>bold <code>code</code> and <em>em</em> here</strong></p>",
    )
    check_eq(go("`**x**` and `a<b`\n"), "<p><code>**x**</code> and <code>a&lt;b</code></p>")


@test("inline: unmatched markers stay literal")
def t7():
    check_eq(go("2 * 3 = 6\n"), "<p>2 * 3 = 6</p>")
    check_eq(go("a ** b\n"), "<p>a ** b</p>")
    check_eq(go("one `two\n"), "<p>one `two</p>")
    check_eq(go("**a*\n"), "<p>*<em>a</em></p>")
    check_eq(go("**** and ``\n"), "<p>**** and ``</p>")


@test("inline: links and escaping")
def t8():
    check_eq(
        go("see [the *docs*](http://x.org/a?b=1&c=2) now [x] [y](z\n"),
        '<p>see <a href="http://x.org/a?b=1&amp;c=2">the <em>docs</em></a> now [x] [y](z</p>',
    )
    check_eq(go("<b>&amp;</b>\n"), "<p>&lt;b&gt;&amp;amp;&lt;/b&gt;</p>")
    check_eq(go("- [a](b) and **c**\n"), '<ul>\n<li><a href="b">a</a> and <strong>c</strong></li>\n</ul>')


@test("a whole document")
def t9():
    doc = (
        "# Title\n\nIntro with *style*.\n\n## List\n\n- one\n- two **bold**\n\n1. first\n2. second\n\n"
        "```\ncode <here>\n```\n\n---\n\nEnd [link](u).\n"
    )
    exp = (
        "<h1>Title</h1>\n<p>Intro with <em>style</em>.</p>\n<h2>List</h2>\n<ul>\n<li>one</li>\n<li>two <strong>bold</strong></li>\n</ul>\n"
        "<ol>\n<li>first</li>\n<li>second</li>\n</ol>\n<pre><code>code &lt;here&gt;\n</code></pre>\n<hr>\n<p>End <a href=\"u\">link</a>.</p>"
    )
    check_eq(go(doc), exp)


@test("missing file")
def t10():
    out = run_ok(["/no/such/file.md"])
    check(out.startswith("cannot read"), "want 'cannot read ...', got %r" % out[:80])


main("a04-markdown")
