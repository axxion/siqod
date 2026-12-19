#!/usr/bin/env python3
"""Turns a golden file of the reference shaper into the lines `src/font_cases.sq` reads (`SIQ_ARABIC_GOLDEN=file`), one per sample:
`font file name <TAB> code points (decimal, spaces) <TAB> glyph ids <TAB> clusters`, the glyphs in LOGICAL order (the first glyph belongs to the first character); a file whose samples have `example_group` (a set of runs with language tags, cluster levels and features switched off) adds `<TAB> language <TAB> cluster level <TAB> features off (comma list or -) <TAB> group`.
With `--pos` four more columns follow (the last four): the advances and offsets of each glyph, `x_advance y_advance x_offset y_offset`, each a list of integers in the same order as the glyph ids; the tests that read them compare the positions too.
Two inputs: the JSONL of `docs/arabic-validation.md` (one object per line with `font`, `cps`, `order` ("visual" or "logical") and `g`: a list of `{gid, cl, ...}`), or one JSON object
with a `samples` list whose items have `text`, `font` and `glyphs` (`gid`, `cluster`, ...) in the visual order of a right-to-left run. Usage: golden_to_tsv.py [--pos] golden.json[l] > golden.tsv"""
import json
import os
import sys


def rows(path, pos):
    text = open(path, encoding="utf-8").read()
    try:
        doc = json.loads(text)
        samples = doc["samples"] if isinstance(doc, dict) else doc
        for s in samples:
            extra = [s.get("language", ""), str(s.get("cluster_level", 0)), ",".join(x.lstrip("-") for x in s.get("features", [])) or "-", s.get("example_group", "-")] if "example_group" in s else []
            yield s["font"], [ord(c) for c in s["text"]], s["glyphs"][::-1], "gid", "cluster", extra, ("x_advance", "y_advance", "x_offset", "y_offset")
        return
    except json.JSONDecodeError:
        pass
    for line in text.splitlines():
        if line.strip():
            s = json.loads(line)
            g = s["g"] if s.get("order", "visual") == "logical" else s["g"][::-1]
            yield os.path.basename(s["font"]), s["cps"], g, "gid", "cl", [], ("ax", "ay", "dx", "dy")


def main():
    sys.stdout.reconfigure(newline="\n")
    pos = "--pos" in sys.argv[1:]
    args = [a for a in sys.argv[1:] if a != "--pos"]
    for font, cps, glyphs, kg, kc, extra, kp in rows(args[0], pos):
        cols = [font, " ".join(map(str, cps)), " ".join(str(g[kg]) for g in glyphs), " ".join(str(g[kc]) for g in glyphs)] + extra
        if pos:
            cols += [" ".join(str(g[k]) for g in glyphs) for k in kp]
        print("\t".join(cols))


if __name__ == "__main__":
    main()
