"""The first message of one run: core spec, the sheet of the shape, the task and how it is checked.

    python prompt.py SHAPE TASK            print the prompt (SHAPE: frame | elm; TASK: 01_counter or 1)
    python prompt.py SHAPE TASK --tokens   only its size in tokens (cl100k_base)

Nothing else goes into a run: not the reference, not the expected dump, not another task. The model answers with
one program in a `siqod` code block; it is saved unedited as `answers/MODEL/SHAPE/TASK.sq`.
"""

import glob
import os
import sys

import tiktoken

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
ENC = tiktoken.get_encoding("cl100k_base")

TEMPLATE = """You write one complete Siqod program for a user interface. First the core of the language, then a sheet on the UI library, then the task.

<core>
{core}
</core>

<sheet>
{sheet}
</sheet>

The library is in the module `pkg.ui`; the sheet shows how to import it. Your program is the whole of `src/main.sq`.

How it is checked: a headless driver runs your program under a script of events (`click LABEL`, `toggle LABEL`, `type LABEL | TEXT`, `inc LABEL`, `dec LABEL`, `back`, `wait MS`, `resolve URL | ok | TEXT`) and prints, after the start and after every step, the semantic tree of the screen, one line per widget in reading order. It must equal the expected tree exactly: texts, labels, values and order. Layout containers and spacers do not appear in it. The lines are:

```
text "Count: 3"
button "Save"                 button "Save" [disabled]
toggle "Dark" = on            (or off)
input "Name" = "Ada"          stepper "Qty" = 3
image "Avatar"                back "Title"
list                          a list; its items are indented under it:
  item "key"                  an item and what it holds, indented under it
```

Task:
{task}

Answer with the complete program in one ```siqod code block and nothing else.
"""


def task_dir(name):
    dirs = sorted(d for d in glob.glob(os.path.join(HERE, "tasks", "*")) if os.path.isdir(d))
    for d in dirs:
        base = os.path.basename(d)
        if name == base or base.startswith(name.zfill(2) + "_"):
            return d
    sys.exit(f"no task {name}")


def read(path):
    return open(path, encoding="utf8").read().replace("\r\n", "\n").strip("\n")


def prompt(shape, task):
    sheet = read(os.path.join(HERE, "sheet_frame.md" if shape == "frame" else "sheet_elm.md"))
    core = read(os.path.join(ROOT, "spec", "core.md"))
    return TEMPLATE.format(core=core, sheet=sheet, task=read(os.path.join(task_dir(task), "task.md")))


def tokens(text):
    return len(ENC.encode(text))


if __name__ == "__main__":
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    if len(args) != 2 or args[0] not in ("frame", "elm"):
        sys.exit(__doc__)
    p = prompt(*args)
    if "--tokens" in sys.argv:
        print(tokens(p))
    else:
        print(p)
