from dataclasses import dataclass


@dataclass
class Row:
    date: str
    region: str
    product: str
    qty: int
    cents: int


def split_fields(line):
    fields = []
    cur = ""
    quoted = False
    i = 0
    while i < len(line):
        c = line[i]
        if quoted:
            if c == '"':
                if i + 1 < len(line) and line[i + 1] == '"':
                    cur += '"'
                    i += 1
                else:
                    quoted = False
            else:
                cur += c
        elif c == '"':
            quoted = True
        elif c == ",":
            fields.append(cur)
            cur = ""
        else:
            cur += c
        i += 1
    fields.append(cur)
    return fields


def parse_cents(s):
    parts = s.strip().split(".")
    if len(parts) > 2 or not parts[0].isdigit():
        return None
    whole = int(parts[0])
    if len(parts) == 1:
        return whole * 100
    frac = parts[1]
    if not frac.isdigit() or len(frac) > 2:
        return None
    return whole * 100 + (int(frac) * 10 if len(frac) == 1 else int(frac))


def parse_row(line):
    f = split_fields(line)
    if len(f) != 5:
        return None
    qty = f[3].strip()
    cents = parse_cents(f[4])
    if not qty.isdigit() or int(qty) <= 0 or cents is None or len(f[0].strip()) != 10:
        return None
    return Row(f[0].strip(), f[1].strip(), f[2].strip(), int(qty), cents)


def parse(text):
    lines = text.replace("\r", "").split("\n")
    rows = []
    skipped = 0
    for line in lines[1:]:
        if line.strip():
            row = parse_row(line)
            if row is None:
                skipped += 1
            else:
                rows.append(row)
    return rows, skipped
