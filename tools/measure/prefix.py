#!/usr/bin/env python3
"""Can the compiler judge a half-written program? (docs/tasks.md 9.205; no model, no network.)

    python tools/measure/prefix.py --siq PATH/TO/siq [--out FILE] [--jobs N]

Every single-file program of corpus/ and examples/ that checks with no error is cut after every token. Each prefix
is checked as it is ("raw") and again with the open delimiters closed ("completed", in several ways, with `todo()`
holes). A diagnostic is located "before the cut" when its span ends before the cut: those are the ones that
cannot be explained by the text simply ending there. The second part injects common mistakes and asks at how many
tokens after the mistake a prefix already reports an error of the full mutant. Only the Python standard library.
"""
import argparse, collections, glob, json, os, pathlib, random, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SETS = ["corpus/tasks", "corpus/library", "corpus/examples", "examples"]
OPEN = {"LParen": b")", "LBracket": b"]", "LBrace": b"\n}", "HashBracket": b"]"}
CLOSE = {"RParen", "RBracket", "RBrace"}
# Ways to finish a prefix, each followed by the closers of its open delimiters.
TAILS = [b"", b" todo()", b"{\ntodo()\n}", b" =todo()", b"\ntodo()"]

# Cuts tried after a mistake: each of the first NEAR, then FAR spread over the rest (so "seen early" is a lower bound).
NEAR, FAR = 8, 8
SIQ = ""
TMP = ""


def run(args, data=None):
    return subprocess.run([SIQ] + args, capture_output=True, timeout=120, input=data)


def write(name, data):
    path = os.path.join(TMP, name)
    with open(path, "wb") as f:
        f.write(data)
    return path


def lex(path):
    """(kind, start, end) of every token that has text."""
    out = run(["lex", path])
    toks = []
    for line in out.stdout.decode("utf-8", "replace").splitlines():
        p = line.split(" ", 4)
        if len(p) >= 4 and p[0] == "T" and p[1] not in ("Newline", "Eof"):
            a, b = int(p[2]), int(p[3])
            if b > a:
                toks.append((p[1], a, b))
    return toks


def check(name, data):
    """Errors of a program text: (code, offset, length). None when the compiler did not answer."""
    path = write(name, data)
    out = run(["check", "--json", path])
    try:
        rep = json.loads(out.stdout.decode("utf-8", "replace"))
    except ValueError:
        return None
    errs = []
    for f in rep:
        for d in f["diagnostics"]:
            if d["severity"] == "error":
                at = d.get("at") or {}
                errs.append((d["code"], at.get("offset", 0), at.get("len", 0)))
    return errs


def syntax(errs):
    return any(e[0] < "E0200" for e in errs)


def closers(toks, k):
    stack = []
    for kind, _, _ in toks[: k + 1]:
        if kind in OPEN:
            stack.append(OPEN[kind])
        elif kind in CLOSE and stack:
            stack.pop()
    return b"".join(reversed(stack)) + b"\n"


def before(errs, cut):
    return [e for e in errs if e[1] + e[2] < cut]


def judge(name, src, toks, k):
    """The raw and completed answers for the prefix that ends with token k."""
    cut = toks[k][2]
    prefix = src[:cut]
    raw = check(name, prefix)
    if raw is None:
        return {"cut": cut, "crash": True}
    r = {"cut": cut, "raw": raw, "crash": False}
    # completed: every tail until one parses with nothing before the cut
    parsed = []
    close = closers(toks, k)
    for tail in TAILS:
        errs = check(name, prefix + tail + close)
        if errs is None:
            r["crash"] = True
            continue
        if not syntax(errs):
            parsed.append(before(errs, cut))
            if not parsed[-1]:
                break
    r["typed"] = bool(parsed)
    r["best"] = min(parsed, key=len) if parsed else None
    return r


def programs():
    out = []
    for d in SETS:
        out += sorted(glob.glob(os.path.join(ROOT, d, "*.sq")))
    return out


def pct(a, b):
    return "%5.1f%%" % (100.0 * a / b) if b else "  n/a"


def quantile(xs, q):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, int(q * len(xs)))] if xs else float("nan")


# ---- injected mistakes -------------------------------------------------------------------------------------------

def mutants(src, toks, rng):
    """(class, first changed byte, mutated source): one candidate list per class, in random order."""
    text = lambda t: src[t[1]:t[2]]
    splice = lambda a, b, new: src[:a] + new + src[b:]
    found = collections.defaultdict(list)
    for i, t in enumerate(toks):
        kind, a, b = t
        nxt = toks[i + 1][0] if i + 1 < len(toks) else ""
        prv = toks[i - 1][0] if i else ""
        if kind == "Ident" and prv == "Dot" and nxt == "LParen":
            found["wrong method name"].append((a, splice(a, b, text(t) + b"_x")))
        if kind == "Int":
            found["wrong type (text for a number)"].append((a, splice(a, b, b'"s"')))
        if kind == "Ident" and prv == "Arrow" and text(t) in (b"Int", b"Str", b"Bool"):
            new = b"Str" if text(t) != b"Str" else b"Int"
            found["wrong return type"].append((a, splice(a, b, new)))
        if kind == "Bang" and nxt == "Ident":
            found["missing effect"].append((a, splice(a, toks[i + 1][2], b"")))
        if kind == "Ident" and nxt not in ("Colon", "LBrace") and prv not in ("Dot", "Fn", "Let", "Var"):
            if any(toks[j][0] in ("Let", "Var") and text(toks[j + 1]) == text(t) for j in range(i - 1)):
                found["unknown variable (typo)"].append((a, splice(a, b, text(t) + b"_x")))
        if kind == "RParen" and prv != "LParen":
            found["extra argument"].append((a, splice(a, a, b",0")))
    for cls, cands in found.items():
        rng.shuffle(cands)
        yield cls, cands


def injected(path):
    """For each class one mutant of this program that the full check rejects, and when a prefix sees it."""
    name = os.path.relpath(path, ROOT).replace("\\", "/")
    src = open(path, "rb").read().replace(b"\r\n", b"\n")
    tmp = "m-" + name.replace("/", "-")
    write(tmp, src)
    toks = lex(os.path.join(TMP, tmp))
    rng = random.Random(name)
    out = []
    for cls, cands in mutants(src, toks, rng):
        for at, bad in cands[:4]:
            full = check(tmp, bad)
            if not full or syntax(full):
                continue
            write(tmp, bad)
            bt = lex(os.path.join(TMP, tmp))
            truth = {(c, o) for c, o, _ in full}
            first = next((i for i, t in enumerate(bt) if t[2] > at), len(bt) - 1)
            seen = None  # (tokens after the mistake, codes)
            last = len(bt) - 1
            near = list(range(first, min(first + NEAR, last)))
            rest = last - first - len(near)
            far = [first + len(near) + rest * i // FAR for i in range(FAR)] if rest > FAR else list(range(first + len(near), last))
            for k in sorted(set(near + far + ([last - 1] if last > first else []))):
                r = judge(tmp, bad, bt, k)
                hits = set()
                for errs in ([before(r.get("raw", []), r["cut"])] + ([r["best"]] if r.get("best") else [])):
                    hits |= {c for c, o, _ in errs if (c, o) in truth}
                if hits:
                    seen = (k - first, len(bt) - 1 - k, sorted(hits))
                    break
            out.append((cls, name, sorted({c for c, _, _ in full}), seen, first < len(bt) - 1))
            break
    return out


# ---- latency -----------------------------------------------------------------------------------------------------

def latency(samples):
    """Milliseconds per check of a prefix, one at a time: a process each, and one resident `siq lsp`.
    (`siq mcp` starts a process for each `check`, so it is not a resident checker.)"""
    base, spawn, resident = [], [], []
    for _ in range(50):
        t = time.perf_counter()
        run(["version"])
        base.append((time.perf_counter() - t) * 1000)
    for prefix in samples:
        path = write("lat.sq", prefix)
        t = time.perf_counter()
        run(["check", "--json", path])
        spawn.append((time.perf_counter() - t) * 1000)
    server = subprocess.Popen([SIQ, "lsp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=open(os.path.join(TMP, "lsp.err"), "wb"), cwd=TMP)

    def send(msg):
        body = json.dumps(dict(msg, jsonrpc="2.0")).encode()
        server.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        server.stdin.flush()

    def receive():
        size = 0
        while True:
            line = server.stdout.readline()
            if not line:
                raise SystemExit("lsp: the server ended: %s %r" % (server.wait(), open(os.path.join(TMP, "lsp.err"), "rb").read()[:400]))
            if not line.strip():
                break
            if line.lower().startswith(b"content-length:"):
                size = int(line.split(b":")[1])
        return json.loads(server.stdout.read(size))

    def until(wanted):
        while True:
            msg = receive()
            if wanted(msg):
                return msg

    published = lambda m: m.get("method") == "textDocument/publishDiagnostics"
    uri = pathlib.Path(write("lsp.sq", b"")).as_uri()
    send({"id": 1, "method": "initialize", "params": {"capabilities": {}}})
    until(lambda m: m.get("id") == 1)
    send({"method": "initialized", "params": {}})
    send({"method": "textDocument/didOpen", "params": {"textDocument": {
        "uri": uri, "languageId": "siqod", "version": 1, "text": ""}}})
    until(published)
    for i, prefix in enumerate(samples, 2):
        send_at = time.perf_counter()
        send({"method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri, "version": i},
            "contentChanges": [{"text": prefix.decode("utf-8", "replace")}]}})
        until(published)
        resident.append((time.perf_counter() - send_at) * 1000)
    server.kill()
    server.wait(timeout=30)
    return base, spawn, resident


def report_raw(say, live):
    """Every error of the raw prefixes by where it lies: before the last token, on it, or at the very end."""
    groups = [("ends before the cut", lambda e, cut: e[1] + e[2] < cut),
              ("ends at the cut, on text (the last token or a span up to it)", lambda e, cut: e[1] + e[2] >= cut and e[2] > 0),
              ("empty span at the cut (the text just ended)", lambda e, cut: e[1] >= cut and e[2] == 0)]
    say()
    say("errors of the raw prefixes by place (code: prefixes that carry it)")
    for title, test in groups:
        count, ex = collections.Counter(), {}
        for w, r in live:
            for c in {e[0] for e in r["raw"] if test(e, r["cut"])}:
                count[c] += 1
                ex.setdefault(c, "%s after %r" % (w[0], w[1][: r["cut"]][-30:].decode("utf-8", "replace")))
        say("  " + title)
        for c, v in count.most_common():
            say("    %s %6d  %s" % (c, v, ex[c]))


def report_injected(say, pool, ok, openworld):
    muts = [x for xs in pool.map(injected, ok) for x in xs]
    say()
    say("injected mistakes: one mutant per program and class that the full check rejects (not by syntax)")
    say("seen early: some prefix before the last token reports, before its cut, an error the full mutant has")
    say("(cuts tried: each of the first %d after the mistake, then %d spread over the rest: a lower bound)" % (NEAR, FAR))
    say("'reliable': the same, not counting the codes that also reject valid prefixes (%s)" % " ".join(openworld))
    say("  class                             mutants  seen early        reliable          median tokens after (seen)")
    for cls in sorted({m[0] for m in muts}):
        ms = [m for m in muts if m[0] == cls]
        seen = [m for m in ms if m[3]]
        rel = [m for m in seen if set(m[3][2]) - set(openworld)]
        med = quantile([m[3][0] for m in seen], 0.5)
        say("  %-32s %7d  %5d %s      %5d %s      %s" % (cls, len(ms), len(seen), pct(len(seen), len(ms)), len(rel), pct(len(rel), len(ms)), med if seen else "-"))
        cc = collections.Counter(c for m in ms for c in m[2])
        say("      codes of the full check: " + ", ".join("%s %d" % x for x in cc.most_common(5)))
        cs = collections.Counter(c for m in seen for c in m[3][2])
        say("      codes seen early: " + (", ".join("%s %d" % x for x in cs.most_common(5)) or "none"))
        none = sum(1 for m in ms if not m[4])
        if none:
            say("      %d mutated the last token (no shorter prefix holds the mistake): seen early %d of the other %d" % (none, len(seen), len(ms) - none))


def report_latency(say, work):
    rng = random.Random(9205)
    raw = [w[1][: w[2][w[3]][2]] for w in rng.sample(work, min(500, len(work)))]
    closed = [w[1][: w[2][w[3]][2]] + closers(w[2], w[3]) for w in rng.sample(work, min(500, len(work)))]
    base, spawn, resident = latency(raw)
    _, spawn2, resident2 = latency(closed)
    say()
    say("latency of one check, one at a time, %d prefixes, milliseconds (median / 95th percentile / maximum)" % len(raw))
    for title, xs in (("process start alone (`siq version`)", base),
                      ("a process per check, raw prefix", spawn), ("a process per check, closed prefix", spawn2),
                      ("resident `siq lsp`, raw prefix", resident), ("resident `siq lsp`, closed prefix", resident2)):
        say("  %-38s %7.1f / %7.1f / %7.1f" % (title, quantile(xs, 0.5), quantile(xs, 0.95), max(xs)))
    say("  cores: %d, host: %s" % (os.cpu_count(), sys.platform))


def save(path, lines):
    with open(path, "w", newline="\n") as f:
        f.write("\n".join(lines) + "\n")


def main():
    global SIQ, TMP
    ap = argparse.ArgumentParser()
    ap.add_argument("--siq", required=True)
    ap.add_argument("--out")
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) // 2))
    ap.add_argument("--injected-only", metavar="CODES", help="only the injected mistakes; CODES: those that also reject valid prefixes")
    ap.add_argument("--latency-only", action="store_true", help="only the latency table")
    ap.add_argument("--raw-only", action="store_true", help="only the raw prefixes, their errors by place")
    a = ap.parse_args()
    SIQ = os.path.abspath(a.siq)
    lines = []

    def say(s=""):
        lines.append(s)
        print(s, flush=True)

    with tempfile.TemporaryDirectory() as TMP, ThreadPoolExecutor(a.jobs) as pool:
        ok, skipped, work = [], 0, []
        for path in programs():
            name = os.path.relpath(path, ROOT).replace("\\", "/")
            src = open(path, "rb").read().replace(b"\r\n", b"\n")
            tmp = name.replace("/", "-")
            if check(tmp, src) != []:
                skipped += 1
                continue
            toks = lex(os.path.join(TMP, tmp))
            ok.append(path)
            for k in range(len(toks) - 1):
                work.append((tmp, src, toks, k))

        if a.raw_only:
            def raw(item):
                tmp, src, toks, k = item
                cut = toks[k][2]
                return item, {"cut": cut, "raw": check("%d-%s" % (k, tmp), src[:cut])}

            done = list(pool.map(raw, work, chunksize=8))
            live = [(w, r) for w, r in done if r["raw"] is not None]
            say("raw prefixes: %d, no report on %d" % (len(done), len(done) - len(live)))
            report_raw(say, live)
            if a.out:
                save(a.out, lines)
            return

        if a.latency_only:
            report_latency(say, work)
            if a.out:
                save(a.out, lines)
            return

        if a.injected_only is not None:
            report_injected(say, pool, ok, a.injected_only.split())
            report_latency(say, [(tmp, src, toks, k) for tmp, src, toks, k in work])
            if a.out:
                save(a.out, lines)
            return

        def one(item):
            tmp, src, toks, k = item
            return judge("%d-%s" % (k, tmp), src, toks, k)

        res = list(pool.map(one, work, chunksize=8))
        n = len(res)
        live = [(w, r) for w, r in zip(work, res) if not r["crash"]]
        say("Prefixes of valid programs (tools/measure/prefix.py)")
        say("programs: %d single-file programs of %s that check clean (%d left out: they do not)" % (len(ok), ", ".join(SETS), skipped))
        say("prefixes: %d (a cut after every token but the last); compiler crashed or gave no report on %d" % (n, n - len(live)))
        m = len(live)
        anyraw = sum(1 for _, r in live if r["raw"])
        rawbefore = sum(1 for _, r in live if [e for e in before(r["raw"], r["cut"]) if e[0] != "E0005"])
        rawparse = sum(1 for _, r in live if not syntax(r["raw"]))
        typed = [r for _, r in live if r["typed"]]
        wrong = [r for r in typed if r["best"]]
        say()
        say("the prefix as it is")
        say("  any error                                        %6d  %s" % (anyraw, pct(anyraw, m)))
        say("  parses, so names and types are checked           %6d  %s" % (rawparse, pct(rawparse, m)))
        say("  false rejection: an error before the cut")
        say("    (the unclosed delimiter E0005 not counted)     %6d  %s" % (rawbefore, pct(rawbefore, m)))
        say("completed (open delimiters closed, `todo()` holes; the best of %d ways)" % len(TAILS))
        say("  a completion parses: a type-level answer         %6d  %s" % (len(typed), pct(len(typed), m)))
        say("  none parses: no answer                           %6d  %s" % (m - len(typed), pct(m - len(typed), m)))
        say("  false rejection: every completion has an error")
        say("    before the cut (of the parsed ones)            %6d  %s" % (len(wrong), pct(len(wrong), len(typed))))
        say("programs with at least one false rejection: %d of %d" % (len({w[0] for w, r in live if r["typed"] and r["best"]}), len(ok)))

        say()
        say("codes of the false rejections (prefixes that carry the code; first program that shows it)")
        for title, get in (("as it is", lambda r: [e for e in before(r["raw"], r["cut"]) if e[0] != "E0005"]),
                           ("completed", lambda r: r["best"] or [])):
            count, ex = collections.Counter(), {}
            for w, r in live:
                for c in {e[0] for e in get(r)}:
                    count[c] += 1
                    ex.setdefault(c, w[0])
            say("  " + title)
            for c, v in count.most_common():
                say("    %s %6d  %s" % (c, v, ex[c]))
        openworld = sorted({e[0] for r in wrong for e in r["best"]})
        report_raw(say, live)

        # item boundaries: a cut after a `}` that closes a top-level item
        ends = []
        for w, r in live:
            _, _, toks, k = w
            depth = 0
            for kind, _, _ in toks[: k + 1]:
                depth += (kind in OPEN) - (kind in CLOSE)
            if depth == 0 and toks[k][0] == "RBrace":
                ends.append(r)
        bad = sum(1 for r in ends if r["raw"])
        say()
        say("cuts after a complete top-level `{ .. }` item: %d, with an error: %d  %s" % (len(ends), bad, pct(bad, len(ends))))
        c = collections.Counter(c for r in ends for c in {e[0] for e in r["raw"]})
        say("  codes: " + ", ".join("%s %d" % x for x in c.most_common()))

        report_injected(say, pool, ok, openworld)
        report_latency(say, work)
    if a.out:
        save(a.out, lines)


if __name__ == "__main__":
    main()
