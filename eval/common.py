"""Shared helpers of the evaluation kit: paths, the comparison rule, digests, token counts, the task-set hash."""
import hashlib
import json
import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))
KIT = os.path.dirname(HERE)                       # the folder that holds eval/ (the repository root or a copied kit)
EXT = {"siqod": ".sq", "python": ".py", "rust": ".rs", "go": ".go"}
LANGS = list(EXT)
MAX_ATTEMPTS = 4                                   # attempt 1 is the first answer, 2 to 4 are the repairs
BATCH = 20                                         # units per batch
TASK_FILES = ("prompt.md", "visible.json", "hidden.json")


def tasks_dir():
    return os.environ.get("EVAL_TASKS") or os.path.join(KIT, "eval-private", "tasks")


def manifest_path():
    return os.environ.get("EVAL_MANIFEST") or os.path.join(HERE, "manifest.json")


def runs_dir():
    return os.environ.get("EVAL_RUNS") or os.path.join(KIT, "eval-runs")


def load_manifest():
    with open(manifest_path(), encoding="utf-8") as f:
        return json.load(f)


def norm(s):
    """The comparison rule: CRLF becomes LF, trailing whitespace at the END of the whole output is dropped. Nothing
    else is normalised (a wrong space inside a line, or at the end of a line, fails)."""
    return s.replace("\r\n", "\n").rstrip()


def canon(stdout, files):
    return json.dumps({"stdout": norm(stdout), "files": {k: norm(v) for k, v in sorted(files.items())}},
                      sort_keys=True, ensure_ascii=True, separators=(",", ":"))


def digest(salt, stdout, files):
    return hashlib.sha256((salt + canon(stdout, files)).encode("utf-8")).hexdigest()


def sha256_bytes(b):
    return hashlib.sha256(b).hexdigest()


def file_lf_bytes(path):
    with open(path, "rb") as f:
        return f.read().replace(b"\r\n", b"\n")


def task_hash(tdir):
    """sha256 of one task folder: its three files, read with LF line ends."""
    h = hashlib.sha256()
    for n in TASK_FILES:
        h.update(n.encode() + b"\0" + sha256_bytes(file_lf_bytes(os.path.join(tdir, n))).encode() + b"\n")
    return h.hexdigest()


def taskset_hash(tasks, ids):
    """sha256 over the sorted task ids and their folder hashes."""
    h = hashlib.sha256()
    for i in sorted(ids):
        h.update(i.encode() + b"\0" + task_hash(os.path.join(tasks, i)).encode() + b"\n")
    return h.hexdigest()


def load_task(tasks, tid):
    d = os.path.join(tasks, tid)
    out = {}
    for n in TASK_FILES:
        with open(os.path.join(d, n), encoding="utf-8", newline="") as f:
            out[n] = f.read()
    return {"prompt": out["prompt.md"], "visible": json.loads(out["visible.json"]), "hidden": json.loads(out["hidden.json"])}


# ------------------------------------------------------------------------------------------------ tokens
try:
    import tiktoken
    _ENC = tiktoken.get_encoding("cl100k_base")
    TOK_COUNTER = "tiktoken-cl100k_base"
except Exception:                                  # no tiktoken or no cached vocabulary: a labelled proxy
    _ENC = None
    TOK_COUNTER = "proxy-regex"


def count_tokens(text):
    """Tokens by the offline tokenizer when there is one; otherwise a crude proxy (words, numbers, and each other
    character), which the log labels `proxy-regex`: proxy counts are never mixed with real ones in a table."""
    if _ENC is not None:
        return len(_ENC.encode(text, disallowed_special=()))
    return len(re.findall(r"[A-Za-z_][A-Za-z0-9_]*|\d+|\S", text))


# ------------------------------------------------------------------------------------------------ text hygiene
def scrub(text, *paths):
    """Remove machine-specific paths and user names from anything printed to a solver or written to a log."""
    for p in paths:
        if p:
            for q in {p, p.replace("\\", "/"), os.path.abspath(p), os.path.abspath(p).replace("\\", "/")}:
                text = text.replace(q, "<dir>")
    text = re.sub(r"[A-Za-z]:[\\/]+Users[\\/]+[^\\/\s\"']+", "<home>", text)
    text = re.sub(r"/(?:home|Users)/[^/\s\"']+", "<home>", text)
    text = re.sub(r"[A-Za-z]:[\\/][^\s\"']*", "<path>", text)
    return text


def cap_blocks(text, limit, sep="\n\n"):
    """Cut a long message at the end of a block (a diagnostic), never in the middle of one."""
    text = text.replace("\r\n", "\n").strip()
    if len(text) <= limit:
        return text
    kept, size = [], 0
    for b in text.split(sep):
        if size + len(b) + len(sep) > limit and kept:
            break
        kept.append(b[:limit] if not kept else b)
        size += len(b) + len(sep)
    return sep.join(kept) + f"\n... (more diagnostics not shown: {len(text) - size} characters)"


def tail_lines(text, n=6, width=300):
    ls = [l[:width] for l in text.replace("\r\n", "\n").strip().split("\n") if l.strip()]
    return "\n".join(ls[-n:])
