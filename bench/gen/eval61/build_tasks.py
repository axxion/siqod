"""Writes eval61/tasks/NNN/task.md and cases.json from the 100 tasks of bench/gen/tasks (6.1 phase A).

    python build_tasks.py

The text is the pilot's task text and the cases are the pilot's cases, so a pilot result stays comparable; the
numbering is the pilot's (`042-...` becomes `042`, the slug goes into cases.json). cases.json:

    {"id": "042", "slug": "...", "cases": [{"args": ["a", "b"], "stdin": "", "expected": "line"}, ...]}

`stdin` is given to the program on its standard input (empty in the 100 tasks; the larger tasks of 6.1 use it).
"""
import json
import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))
PILOT = os.path.join(HERE, "..", "tasks")


def main():
    out = os.path.join(HERE, "tasks")
    n = 0
    for name in sorted(os.listdir(PILOT)):
        m = re.match(r"(\d{3})-(.+)$", name)
        if not m:
            continue
        num, slug = m.groups()
        text = open(os.path.join(PILOT, name, "task.md"), encoding="utf-8").read().replace("\r\n", "\n")
        cases = []
        raw = open(os.path.join(PILOT, name, "cases.txt"), encoding="utf-8").read().replace("\r\n", "\n")
        for line in raw.split("\n"):
            if "=>" not in line:
                continue
            args, want = line.split("=>", 1)
            cases.append({"args": args.split(), "stdin": "", "expected": want[1:] if want.startswith(" ") else want})
        d = os.path.join(out, num)
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, "task.md"), "w", encoding="utf-8", newline="\n") as f:
            f.write(text.rstrip("\n") + "\n")
        with open(os.path.join(d, "cases.json"), "w", encoding="utf-8", newline="\n") as f:
            f.write('{"id": %s, "slug": %s, "cases": [\n' % (json.dumps(num), json.dumps(slug)))
            f.write(",\n".join(" " + json.dumps(c, ensure_ascii=False) for c in cases))
            f.write("\n]}\n")
        n += 1
    print(f"{n} tasks in {out}")


if __name__ == "__main__":
    main()
