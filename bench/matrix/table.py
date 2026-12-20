#!/usr/bin/env python3
"""Render a four-column Rust matrix JSON file as a Markdown table (SP.7).

    python bench/matrix/table.py INPUT.json [--out OUT.md]

Columns: suite, program, Rust ms, Rust+ovf ms, Siqod ms, Siqod-unchk ms,
Siqod/Rust, Siqod/Rust+ovf, Unchk/Rust, spread, checksum.
Standard library only; nothing is downloaded.
"""
import json
import sys


def fmt_ms(entry):
    if not entry or entry.get("min_ms") is None:
        return "-"
    return f"{entry['min_ms']:.1f}"


def fmt_ratio(a, b):
    if not a or not b:
        return "-"
    va, vb = a.get("min_ms"), b.get("min_ms")
    if va is None or vb is None or vb <= 0:
        return "-"
    return f"{va / vb:.2f}"


def fmt_spread(entry):
    if not entry or entry.get("spread_pct") is None:
        return "-"
    return f"{entry['spread_pct']:.1f}%"


def render(data):
    meta = data.get("meta", {})
    lines = []
    header_parts = []
    if meta.get("runs") is not None:
        header_parts.append(f"runs={meta['runs']}")
    if meta.get("smoke"):
        header_parts.append("smoke=1")
    if meta.get("layout_seed") is not None:
        header_parts.append(f"SIQ_LAYOUT_SEED={meta['layout_seed']}")
    if meta.get("cpu_load") is not None:
        header_parts.append(f"load={meta['cpu_load']}")
    if header_parts:
        lines.append("<!-- matrix: " + ", ".join(header_parts) + " -->")
        lines.append("")
    lines.append(
        "| suite | program | Rust ms | Rust+ovf ms | Siqod ms | Siqod-unchk ms | "
        "Siqod/Rust | Siqod/Rust+ovf | Unchk/Rust | spread (sq) | checksum |"
    )
    lines.append("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|")
    for r in data.get("results", []):
        cols = r.get("columns", {})
        rs = cols.get("rs")
        rs_ovf = cols.get("rs_ovf")
        sq = cols.get("sq")
        sq_u = cols.get("sq_unchk")
        chk = "equal" if r.get("ok") else "DIFFERENT"
        sample = (r.get("checksum") or "")[:28]
        lines.append(
            f"| {r['suite']} | {r['program']} | {fmt_ms(rs)} | {fmt_ms(rs_ovf)} | "
            f"{fmt_ms(sq)} | {fmt_ms(sq_u)} | {fmt_ratio(sq, rs)} | {fmt_ratio(sq, rs_ovf)} | "
            f"{fmt_ratio(sq_u, rs)} | {fmt_spread(sq)} | {chk}: {sample} |"
        )
    skipped = data.get("skipped", [])
    if skipped:
        lines.append("")
        lines.append("Skipped (no Rust twin):")
        for s in skipped:
            lines.append(f"- `{s['suite']}/{s['program']}`: {s['reason']}")
    return "\n".join(lines) + "\n"


def main(argv):
    if not argv or argv[0] in ("-h", "--help"):
        print(__doc__)
        return 0
    inp = argv[0]
    out = None
    if len(argv) >= 3 and argv[1] == "--out":
        out = argv[2]
    with open(inp, "r", encoding="utf-8") as f:
        data = json.load(f)
    md = render(data)
    if out:
        with open(out, "w", encoding="utf-8", newline="\n") as f:
            f.write(md)
    else:
        sys.stdout.write(md)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
