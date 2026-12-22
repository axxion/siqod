"""A JSON Schema validator for the keywords of the SPDX 2.3, CycloneDX 1.6 and SARIF 2.1.0 schemas, standard library only.

    python -I jsonschema_small.py SCHEMA DOCUMENT...     exit 0: all valid, 1: a document is not, 2: the schema cannot be judged
    python -I jsonschema_small.py --self-test            the validator against small schemas of its own

It is not a general validator. A schema that holds a keyword or a format this file does not know is refused (exit 2), so a
rule is never skipped in silence. A `$ref` to a file that is not beside the schema is printed as `unchecked REF at PATH`
for every value that reaches it (`jsf-0.82.schema.json` and `spdx.schema.json`, the licence list of CycloneDX, are two)."""

import datetime
import json
import os
import re
import sys

ANNOTATIONS = {"$schema", "$id", "id", "title", "description", "$comment", "examples", "default", "meta:enum", "deprecated"}
KEYWORDS = {
    "$ref", "definitions", "type", "enum", "pattern", "format", "minimum", "maximum", "minLength", "maxLength", "minItems",
    "maxItems", "uniqueItems", "items", "additionalItems", "required", "properties", "additionalProperties", "anyOf", "oneOf",
}


class Unjudged(Exception):
    pass


def date_time(s):
    m = re.fullmatch(r"(\d{4})-(\d\d)-(\d\d)[Tt](\d\d):(\d\d):(\d\d)(\.\d+)?([Zz]|[+-](\d\d):(\d\d))", s, re.ASCII)
    if not m:
        return False
    try:
        datetime.date(int(m[1]), int(m[2]), int(m[3]))
    except ValueError:
        return False
    return int(m[4]) < 24 and int(m[5]) < 60 and int(m[6]) <= 60 and (m[9] is None or (int(m[9]) < 24 and int(m[10]) < 60))


def reference(s, ascii_only):
    """RFC 3986 (3987 with `ascii_only` off) as far as the characters go: none that must be escaped, whole `%XX`."""
    if re.search(r'[\x00-\x20"<>\\^`{|}\x7f]', s) or re.search(r"%(?![0-9A-Fa-f]{2})", s) or s.count("#") > 1:
        return False
    if ascii_only and not s.isascii():
        return False
    head = re.split(r"[/?#]", s, maxsplit=1)[0]
    return ":" not in head or re.fullmatch(r"[A-Za-z][A-Za-z0-9+.-]*", head.split(":", 1)[0]) is not None


FORMATS = {
    "date-time": date_time,
    "uri": lambda s: reference(s, True) and re.match(r"[A-Za-z][A-Za-z0-9+.-]*:", s) is not None,
    "uri-reference": lambda s: reference(s, True),
    "iri-reference": lambda s: reference(s, False),
    "idn-email": lambda s: re.fullmatch(r"[^@\s]+@[^@\s]+", s) is not None,
}


def is_type(v, t):
    if t == "object":
        return isinstance(v, dict)
    if t == "array":
        return isinstance(v, list)
    if t == "string":
        return isinstance(v, str)
    if t == "boolean":
        return isinstance(v, bool)
    if t == "null":
        return v is None
    if isinstance(v, bool):
        return False
    if t == "integer":
        return isinstance(v, int) or (isinstance(v, float) and v.is_integer())
    if t == "number":
        return isinstance(v, (int, float))
    raise Unjudged(f"unknown type `{t}`")


def canon(v):
    """Equality as JSON has it: `true` is not 1, the order of the members of an object does not count."""
    if isinstance(v, bool):
        return ("b", v)
    if isinstance(v, (int, float)):
        return ("n", v)
    if isinstance(v, list):
        return ("a", tuple(canon(x) for x in v))
    if isinstance(v, dict):
        return ("o", tuple(sorted((k, canon(x)) for k, x in v.items())))
    return ("s", v)


def pattern(p):
    # The patterns of a schema are ECMA 262: there `$` is the end of the text, never before a last newline.
    return re.compile(re.sub(r"(?<!\\)\$$", r"\\Z", p), re.ASCII)


def check_schema(s, where="#"):
    """Refuses a schema with a keyword, a format or a pattern that `validate` would not enforce."""
    if isinstance(s, bool):
        return
    if not isinstance(s, dict):
        raise Unjudged(f"{where}: not a schema")
    for k, v in s.items():
        if k in ANNOTATIONS:
            continue
        if k not in KEYWORDS:
            raise Unjudged(f"{where}: keyword `{k}` is not implemented")
        if k == "format" and v not in FORMATS:
            raise Unjudged(f"{where}: format `{v}` is not implemented")
        if k == "pattern":
            pattern(v)
        if k in ("properties", "definitions"):
            for name, sub in v.items():
                check_schema(sub, f"{where}/{k}/{name}")
        elif k in ("anyOf", "oneOf") or (k == "items" and isinstance(v, list)):
            for i, sub in enumerate(v):
                check_schema(sub, f"{where}/{k}/{i}")
        elif k in ("items", "additionalItems", "additionalProperties"):
            check_schema(v, f"{where}/{k}")


def validate(root, s, v, path, errors, unchecked):
    if s is True:
        return
    if s is False:
        errors.append(f"{path}: not allowed")
        return
    if "$ref" in s:
        ref = s["$ref"]
        if not ref.startswith("#/"):
            unchecked.add(f"{ref} at {path}")
        else:
            target = root
            for part in ref[2:].split("/"):
                target = target[part.replace("~1", "/").replace("~0", "~")]
            validate(root, target, v, path, errors, unchecked)
        # Up to draft 7 the keywords beside a `$ref` do not count.
        if re.search(r"draft-0[4-7]", root.get("$schema", "")):
            return
    if "type" in s:
        types = s["type"] if isinstance(s["type"], list) else [s["type"]]
        if not any(is_type(v, t) for t in types):
            errors.append(f"{path}: not of type {'/'.join(types)}")
            return
    if "enum" in s and canon(v) not in [canon(e) for e in s["enum"]]:
        errors.append(f"{path}: {json.dumps(v)[:80]} is not one of the values of the enum")
    for key in ("anyOf", "oneOf"):
        if key in s:
            passed, seen, first = 0, set(), []
            for sub in s[key]:
                e, u = [], set()
                validate(root, sub, v, path, e, u)
                if not e:
                    passed += 1
                    seen |= u
                elif not first:
                    first = e[:2]
            unchecked |= seen
            if passed == 0:
                errors.append(f"{path}: matches no schema of {key} (first: {first})")
            elif key == "oneOf" and passed > 1:
                errors.append(f"{path}: matches {passed} schemas of oneOf")
    if isinstance(v, str):
        if "pattern" in s and not pattern(s["pattern"]).search(v):
            errors.append(f"{path}: {json.dumps(v)[:80]} does not match {s['pattern']}")
        if "format" in s and not FORMATS[s["format"]](v):
            errors.append(f"{path}: {json.dumps(v)[:80]} is not a {s['format']}")
        if len(v) < s.get("minLength", 0) or len(v) > s.get("maxLength", len(v)):
            errors.append(f"{path}: length {len(v)} is out of range")
    elif isinstance(v, (int, float)) and not isinstance(v, bool):
        if v < s.get("minimum", v) or v > s.get("maximum", v):
            errors.append(f"{path}: {v} is out of range")
    elif isinstance(v, list):
        if len(v) < s.get("minItems", 0) or len(v) > s.get("maxItems", len(v)):
            errors.append(f"{path}: {len(v)} items is out of range")
        if s.get("uniqueItems") and len({canon(x) for x in v}) != len(v):
            errors.append(f"{path}: items are not unique")
        items = s.get("items", True)
        for i, x in enumerate(v):
            sub = items if not isinstance(items, list) else items[i] if i < len(items) else s.get("additionalItems", True)
            validate(root, sub, x, f"{path}[{i}]", errors, unchecked)
    elif isinstance(v, dict):
        for name in s.get("required", []):
            if name not in v:
                errors.append(f"{path}: `{name}` is missing")
        props = s.get("properties", {})
        for name, x in v.items():
            if name in props:
                validate(root, props[name], x, f"{path}.{name}", errors, unchecked)
            elif s.get("additionalProperties", True) is False:
                errors.append(f"{path}: `{name}` is not a property of the schema")
            else:
                validate(root, s.get("additionalProperties", True), x, f"{path}.{name}", errors, unchecked)


def load(path):
    """JSON as RFC 8259 has it: UTF-8, no `NaN`, no name twice in one object."""

    def pairs(members):
        out = {}
        for k, v in members:
            if k in out:
                raise ValueError(f"`{k}` is twice in one object")
            out[k] = v
        return out

    def constant(c):
        raise ValueError(f"{c} is not JSON")

    with open(path, "rb") as f:
        return json.loads(f.read().decode("utf-8"), object_pairs_hook=pairs, parse_constant=constant)


def judge(schema, value):
    errors, unchecked = [], set()
    validate(schema, schema, value, "$", errors, unchecked)
    return errors, unchecked


def self_test():
    d7 = "http://json-schema.org/draft-07/schema#"
    cases = [
        # (schema, values it takes, values it refuses)
        ({"type": "integer", "minimum": 1, "maximum": 3}, [1, 3], [0, 4, True, "1", 1.5]),
        ({"type": ["string", "null"], "minLength": 2, "maxLength": 3}, ["ab", None], ["a", "abcd", 2]),
        ({"type": "object", "required": ["a"], "properties": {"a": {"type": "string"}}, "additionalProperties": False},
         [{"a": ""}], [{}, {"a": 1}, {"a": "", "b": 0}, []]),
        ({"additionalProperties": {"type": "string"}}, [{"x": "y"}], [{"x": 1}]),
        ({"enum": [1, "a"]}, [1, "a"], [True, 2, "b"]),
        ({"pattern": "^[0-9a-f]+$"}, ["0f"], ["0g", "0f\n", ""]),
        ({"type": "array", "minItems": 1, "maxItems": 2, "uniqueItems": True}, [[1], [1, True]], [[], [1, 2, 3], [1, 1.0]]),
        ({"items": [{"type": "string"}], "additionalItems": False}, [["a"], []], [[1], ["a", "b"]]),
        ({"items": {"type": "string"}}, [["a"]], [["a", 1]]),
        ({"anyOf": [{"type": "string"}, {"minimum": 1}]}, ["", 2], [0]),
        ({"oneOf": [{"type": "integer"}, {"minimum": 2}]}, [1, 2.5], [3, 1.5]),
        ({"$schema": d7, "definitions": {"s": {"type": "string"}}, "items": {"$ref": "#/definitions/s", "maxLength": 1}},
         [["ab"]], [[1]]),
        ({"definitions": {"s": {"type": "string"}}, "items": {"$ref": "#/definitions/s", "maxLength": 1}}, [["a"]], [["ab"]]),
        ({"format": "date-time"}, ["2026-12-23T10:00:00Z", "2026-02-28t23:59:60.5+01:00"],
         ["2026-02-29T00:00:00Z", "2026-12-23 10:00:00Z", "2026-12-23T10:00:00", "2026-12-23T24:00:00Z"]),
        ({"format": "uri"}, ["https://a.example/b%20c"], ["a/b", "https://a b", "https://a/%2"]),
        ({"format": "uri-reference"}, ["siq.toml", "../a", "urn:x"], ["a b", "a\\b", "1:2", "a#b#c"]),
    ]
    for schema, good, bad in cases:
        check_schema(schema)
        for v in good:
            assert not judge(schema, v)[0], (schema, v, judge(schema, v)[0])
        for v in bad:
            assert judge(schema, v)[0], (schema, "takes", v)
    assert judge({"items": {"$ref": "other.json"}}, [1]) == ([], {"other.json at $[0]"})
    for s in ({"not": {}}, {"properties": {"a": {"const": 1}}}, {"anyOf": [{"format": "ipv4"}]}, {"items": [{"if": {}}]}):
        try:
            check_schema(s)
        except Unjudged:
            continue
        raise AssertionError(f"an unknown rule was accepted: {s}")
    print("self-test: ok")


def main(args):
    if args == ["--self-test"]:
        self_test()
        return 0
    if len(args) < 2:
        print(__doc__, file=sys.stderr)
        return 2
    try:
        schema = load(args[0])
        check_schema(schema)
    except (OSError, ValueError, Unjudged) as e:
        print(f"{os.path.basename(args[0])}: {e}", file=sys.stderr)
        return 2
    status = 0
    for doc in args[1:]:
        name = os.path.basename(doc)
        try:
            errors, unchecked = judge(schema, load(doc))
        except (OSError, ValueError) as e:
            errors, unchecked = [f"not JSON: {e}"], set()
        for u in sorted(unchecked):
            print(f"{name}: unchecked {u}")
        for e in errors[:20]:
            print(f"{name}: {e}")
        print(f"{name}: {'invalid' if errors else 'valid'}")
        status = 1 if errors else status
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
