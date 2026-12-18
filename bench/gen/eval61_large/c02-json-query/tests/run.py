import json, os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *
from concurrent.futures import ThreadPoolExecutor


def parallel(fn, items):
    with ThreadPoolExecutor(6) as ex:
        return list(ex.map(fn, items))


def query(doc, qs, pretty=False):
    qs = qs if isinstance(qs, list) else [qs]
    with Workdir() as w:
        p = w.p("in.json")
        open(p, "wb").write(doc.encode("utf-8") if isinstance(doc, str) else doc)
        args = [p] + qs + (["--pretty"] if pretty else [])
        return run_ok(args).replace("\r\n", "\n").rstrip("\n")


SAMPLE = '{"name": "demo", "version": 3, "tags": ["a", "b", "c"], "dep": {"x": {"y": [10, 20, {"z": true}]}, "n": null}, "empty": {}, "list": []}'


@test("paths: keys and indexes")
def t1():
    cases = [
        (".", '{"name":"demo","version":3,"tags":["a","b","c"],"dep":{"x":{"y":[10,20,{"z":true}]},"n":null},"empty":{},"list":[]}'),
        (".name", '"demo"'),
        (".version", "3"),
        (".tags[1]", '"b"'),
        (".dep.x.y[2].z", "true"),
        (".dep.n", "null"),
        (".dep.x", '{"y":[10,20,{"z":true}]}'),
        (".empty", "{}"),
        (".list", "[]"),
    ]
    check_eq(query(SAMPLE, [q for q, _ in cases]), "\n".join(w for _, w in cases))


@test("pretty output")
def t2():
    doc = {"a": [1, 2, {"b": "x", "c": []}], "d": {}, "e": {"f": [[], [3]], "g": None, "h": False}, "s": "q"}
    want = "\n".join([json.dumps(doc, indent=2), json.dumps(doc["a"][2], indent=2), '"q"', json.dumps(doc["e"]["f"], indent=2)])
    check_eq(query(json.dumps(doc), [".", ".a[2]", ".s", ".e.f"], pretty=True), want)


@test("numbers are kept as written")
def t3():
    doc = "[1.50, -0, 1E5, 12345678901234567890, 0.1e-2, 0, -12.0e+3]"
    check_eq(query(doc, [".", "[3]", "[6]"]), doc.replace(" ", "") + "\n12345678901234567890\n-12.0e+3")


@test("string escapes decode and encode")
def t4():
    doc = r'["a\"b\\c\/d", "tab\there", "é中", "😀", "\u0001\u001f\u007f", "line\nfeed\r\b\f", "A\u0000z"]'
    want = '["a\\"b\\\\c/d","tab\\there","é中","\U0001F600","\\u0001\\u001f\u007f","line\\nfeed\\r\\b\\f","A\\u0000z"]'
    check_eq(query(doc, "."), want)


@test("raw non-ASCII text passes through")
def t5():
    doc = '{"grüße": ["naïve", "日本語", "\U0001F600 ok"], "k": "v"}'
    check_eq(query(doc, [".", ".k"]), '{"grüße":["naïve","日本語","\U0001F600 ok"],"k":"v"}\n"v"')


@test("parse errors give the byte offset")
def t6():
    cases = [
        ("", "error: byte 0: unexpected end of input"),
        ('{"a": }', "error: byte 6: unexpected '}'"),
        ("[1,]", "error: byte 3: unexpected ']'"),
        ("[1] x", "error: byte 4: trailing data"),
        ("[tru]", "error: byte 1: invalid literal"),
        ('["a\nb"]', "error: byte 3: control character in string"),
        ("[1.]", "error: byte 1: invalid number"),
        ('["abc', "error: byte 1: unterminated string"),
        (r'["a\qb"]', "error: byte 3: invalid escape"),
        ('["é", ]', "error: byte 7: unexpected ']'"),
    ]
    parallel(lambda c: check_eq(query(c[0], "."), c[1], "document %r" % c[0]), cases)


@test("missing values and bad queries")
def t7():
    cases = [
        (".nope", "error: no value at .nope"),
        (".tags[3]", "error: no value at .tags[3]"),
        (".tags.x", "error: no value at .tags.x"),
        (".name[0]", "error: no value at .name[0]"),
        (".dep.x.q.r", "error: no value at .dep.x.q"),
        ("[0]", "error: no value at [0]"),
        (".dep[1]", "error: no value at .dep[1]"),
        ("name", "error: bad query"),
        (".tags[", "error: bad query"),
        (".tags[x]", "error: bad query"),
        (".[0]", "error: bad query"),
        ("..a", "error: bad query"),
        (".a b", "error: bad query"),
        (".tags[2]", '"c"'),
    ]
    check_eq(query(SAMPLE, [q for q, _ in cases]), "\n".join(w for _, w in cases))


@test("the length step")
def t8():
    check_eq(query(SAMPLE, [".tags.#", ".dep.#", ".empty.#", ".#", ".dep.x.y.#", ".name.#", ".version.#"]),
             "3\n2\n0\n6\n3\nerror: no value at .name.#\nerror: no value at .version.#")


@test("duplicate keys are kept; the first one is found")
def t9():
    check_eq(query('{"a": 1, "b": 2, "a": 3}', [".", ".a"]), '{"a":1,"b":2,"a":3}\n1')


@test("scalars at the top, whitespace everywhere")
def t10():
    check_eq(query("\t[ 1 ,\r\n 2 , { \"a\" : [ ] } , \"x\\ny\" , null ] ", "."), '[1,2,{"a":[]},"x\\ny",null]')


@test("a larger document and deep nesting")
def t11():
    rows = [{"id": i, "name": "item-%d" % i, "tags": ["t%d" % (i % 7), "x"], "price": "%d.%02d" % (i, i % 100)} for i in range(300)]
    text = json.dumps({"rows": rows, "total": 300}, indent=1)
    want = '"item-299"\n"t4"\n300\n' + json.dumps(rows[7], separators=(",", ":"))
    check_eq(query(text, [".rows[299].name", ".rows[123].tags[0]", ".rows.#", ".rows[7]"]), want)
    deep = "[" * 200 + "1" + "]" * 200
    check_eq(query(deep, ["[0]" * 200, "[0]" * 199]), "1\n[1]")


main("c02-json-query")
