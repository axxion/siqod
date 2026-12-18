"""Tokens (tiktoken cl100k_base) of the 24 reference programs and of the same 12 tasks in SwiftUI, Jetpack Compose and React.

    python tokens.py [--json] [--md]

The Siqod programs are the references in `tasks/*/ref_frame.sq` and `ref_elm.sq`, in the compact layout `siq fmt`
writes (the whole file: imports, state and the loop or the `run` call). The others are in `others/`, written by hand
from the task texts in the usual style of each toolkit and formatted as its own tools would. Each is counted twice:
as formatted, and with indentation and blank lines removed (the fairest comparison with Siqod's layout). What a
program needs to start is added to each, as `docs/ui-design.md` 3.9 counts it:

* SwiftUI: `import SwiftUI` and the `@main` app that shows the screen;
* Compose: the activity that calls `setContent` (no imports);
* React: the two imports and `createRoot(...).render(<App />)`.

Imports of other libraries (`URLSession`, Ktor, the navigation component) are not counted, as in 3.9.
"""

import glob
import json
import os
import re
import sys

import tiktoken

HERE = os.path.dirname(os.path.abspath(__file__))
ENC = tiktoken.get_encoding("cl100k_base")


def tok(text):
    return len(ENC.encode(text))


def bare(text):
    """Without indentation and blank lines."""
    return "\n".join(l.strip() for l in text.split("\n") if l.strip())


def split_sections(path):
    out = {}
    cur = None
    for line in open(path, encoding="utf8").read().replace("\r\n", "\n").split("\n"):
        m = re.match(r"//// (\S+)", line)
        if m:
            cur = m.group(1)
            out[cur] = []
        elif cur:
            out[cur].append(line)
    return {k: "\n".join(v).strip("\n") + "\n" for k, v in out.items()}


def swift_entry(code):
    name = re.findall(r"struct (\w+): View", code)[-1]
    return "import SwiftUI\n@main\nstruct DemoApp: App {\n    var body: some Scene {\n        WindowGroup { %s() }\n    }\n}\n" % name


def compose_entry(code):
    name = re.findall(r"@Composable\s*fun (\w+)\(", code)[-1]
    arg = "HttpClient()" if name == "Greeting" else ""
    return "class MainActivity : ComponentActivity() {\n    override fun onCreate(state: Bundle?) {\n        super.onCreate(state)\n        setContent { %s(%s) }\n    }\n}\n" % (name, arg)


REACT_PRE = 'import { useState, useEffect } from "react";\nimport { createRoot } from "react-dom/client";\n'
REACT_POST = 'createRoot(document.getElementById("root")).render(<App />);\n'


def main():
    tasks = sorted(os.path.basename(d) for d in glob.glob(os.path.join(HERE, "tasks", "*")) if os.path.isdir(d))
    swift = split_sections(os.path.join(HERE, "others", "swiftui.swift"))
    kotlin = split_sections(os.path.join(HERE, "others", "compose.kt"))
    react = split_sections(os.path.join(HERE, "others", "react.jsx"))
    rows = []
    for t in tasks:
        d = os.path.join(HERE, "tasks", t)
        frame = open(os.path.join(d, "ref_frame.sq"), encoding="utf8").read().replace("\r\n", "\n")
        elm = open(os.path.join(d, "ref_elm.sq"), encoding="utf8").read().replace("\r\n", "\n")
        sw = swift[t] + "\n" + swift_entry(swift[t])
        kt = kotlin[t] + "\n" + compose_entry(kotlin[t])
        rc = REACT_PRE + "\n" + react[t] + "\n" + REACT_POST
        rows.append({
            "task": t,
            "siqod_frame": tok(frame),
            "siqod_elm": tok(elm),
            "swiftui": tok(sw),
            "swiftui_bare": tok(bare(sw)),
            "compose": tok(kt),
            "compose_bare": tok(bare(kt)),
            "react": tok(rc),
            "react_bare": tok(bare(rc)),
        })
    keys = [k for k in rows[0] if k != "task"]
    total = {k: sum(r[k] for r in rows) for k in keys}
    if "--json" in sys.argv:
        print(json.dumps({"rows": rows, "total": total}, indent=2))
        return
    cols = ["siqod_frame", "siqod_elm", "swiftui", "swiftui_bare", "compose", "compose_bare", "react", "react_bare"]
    head = ["task", "Siqod frame", "Siqod Elm", "SwiftUI", "(bare)", "Compose", "(bare)", "React", "(bare)"]
    if "--md" in sys.argv:
        print("| " + " | ".join(head) + " |")
        print("|" + "---|" * len(head))
        for r in rows:
            print("| " + " | ".join([r["task"]] + [str(r[c]) for c in cols]) + " |")
        print("| **total** | " + " | ".join(f"**{total[c]}**" for c in cols) + " |")
        print("| **against frame** | " + " | ".join(f"{total[c] / total['siqod_frame']:.2f}" for c in cols) + " |")
        return
    print(f"{head[0]:<16}" + "".join(f"{h:>13}" for h in head[1:]))
    for r in rows:
        print(f"{r['task']:<16}" + "".join(f"{r[c]:>13}" for c in cols))
    print(f"{'total':<16}" + "".join(f"{total[c]:>13}" for c in cols))
    print(f"{'against frame':<16}" + "".join(f"{total[c] / total['siqod_frame']:>13.2f}" for c in cols))


if __name__ == "__main__":
    main()
