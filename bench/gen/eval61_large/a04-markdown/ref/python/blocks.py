import re


def heading(line):
    m = re.match(r"(#{1,6}) (.*)$", line)
    return (len(m.group(1)), m.group(2).strip()) if m else None


def item(line):
    m = re.match(r"(?:([-*])|(\d+)\.) (.*)$", line)
    return (m.group(2) is not None, m.group(3).strip()) if m else None


def is_rule(line):
    return len(line) >= 3 and set(line) == {"-"}


def starts_block(line):
    return line.startswith("```") or is_rule(line) or heading(line) or item(line)


def parse(text):
    lines = [l.rstrip() for l in text.split("\n")]
    if lines[-1] == "":
        lines.pop()
    out = []
    i = 0
    while i < len(lines):
        line = lines[i]
        if not line:
            i += 1
        elif line.startswith("```"):
            body = []
            i += 1
            while i < len(lines) and not lines[i].startswith("```"):
                body.append(lines[i])
                i += 1
            i += 1
            out.append(("code", body))
        elif is_rule(line):
            out.append(("rule",))
            i += 1
        elif heading(line):
            out.append(("heading",) + heading(line))
            i += 1
        elif item(line):
            ordered = item(line)[0]
            texts = []
            while i < len(lines) and item(lines[i]) and item(lines[i])[0] == ordered:
                texts.append(item(lines[i])[1])
                i += 1
            out.append(("items", ordered, texts))
        else:
            para = []
            while i < len(lines) and lines[i] and (not para or not starts_block(lines[i])):
                para.append(lines[i].strip())
                i += 1
            out.append(("para", para))
    return out
