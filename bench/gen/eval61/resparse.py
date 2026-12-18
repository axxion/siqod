"""Reads the summary files of `results/*.txt` (the printed tables of `score.py`): the only record of the 6.1 runs in the
repository (the per-run `result.json` files lived in a scratch folder and are not kept). Used by `stats.py`,
`tokens_to_green.py` and `bench/gen/large_gap.py`. No number is invented: a field that a file does not have is None.
"""
import glob
import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))
RESULTS = os.path.join(HERE, "results")

SOLVE = re.compile(r"^(?P<lang>siqod|python|rust|go|ts)\s+(?P<model>\S+)\s+(?P<runs>\d+)\s+(?P<ft>[\d.]+)%\s+\[\s*(?P<ftl>\d+)-\s*(?P<fth>\d+)\]"
                   r"\s+(?P<w3>[\d.]+)%\s+\[\s*(?P<w3l>\d+)-\s*(?P<w3h>\d+)\]\s+(?P<cases>[\d.]+)%\s+(?P<checks>[\d.]+)\s*$")
TOKENS = re.compile(r"^(?P<lang>siqod|python|rust|go|ts)\s+(?P<model>\S+)\s+(?P<amed>\d+)\s+(?P<amean>[\d.]+)\s+(?P<spec>\d+)\s+"
                    r"(?P<hrun>\d+)\s+(?P<hsolved>\d+)\s+(?P<arun>\d+)\s+(?P<asolved>\d+)\s*$")
HEAD = re.compile(r"^(?P<runs>\d+) runs, (?P<tasks>\d+) tasks, languages \[(?P<langs>[^\]]*)\], models \[(?P<models>[^\]]*)\]")


def parse(path):
    """{'file', 'runs', 'tasks', 'cells': {(lang, model): {...}}} for a results file (rows of the ALL model and per model)."""
    with open(path, encoding="utf-8") as f:
        lines = f.read().replace("\r\n", "\n").split("\n")
    out = {"file": os.path.basename(path), "title": lines[0] if lines else "", "runs": None, "tasks": None, "cells": {}}
    for ln in lines:
        m = HEAD.match(ln)
        if m:
            out["runs"], out["tasks"] = int(m["runs"]), int(m["tasks"])
        m = SOLVE.match(ln)
        if m:
            n = int(m["runs"])
            c = out["cells"].setdefault((m["lang"], m["model"]), {})
            c.update(runs=n, first_try_pct=float(m["ft"]), within3_pct=float(m["w3"]), checks=float(m["checks"]))
            c["first_try_k"] = round(float(m["ft"]) * n / 100)
            c["within3_k"] = round(float(m["w3"]) * n / 100)
            # the printed percentage must be what k of n gives: a guard against a misread table
            c["roundtrip_ok"] = abs(100 * c["first_try_k"] / n - float(m["ft"])) < 0.051 and abs(100 * c["within3_k"] / n - float(m["w3"])) < 0.051
        m = TOKENS.match(ln)
        if m:
            c = out["cells"].setdefault((m["lang"], m["model"]), {})
            c.update(answer_median=int(m["amed"]), answer_mean=float(m["amean"]), spec_tokens=int(m["spec"]), harness_per_run=int(m["hrun"]),
                     harness_per_solved=int(m["hsolved"]), agent_per_run=int(m["arun"]), agent_per_solved=int(m["asolved"]))
    return out


def all_files():
    return [parse(p) for p in sorted(glob.glob(os.path.join(RESULTS, "*.txt")))]
