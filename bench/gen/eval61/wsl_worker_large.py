"""Runs one job of large.py inside WSL (Linux): `python3 wsl_worker_large.py job.json` prints the result as one JSON line.

Written by large.evaluate_wsl for `--os wsl` (and for Go, which is installed in WSL only).
"""
import json
import sys

import large

if __name__ == "__main__":
    with open(sys.argv[1], encoding="utf-8") as f:
        job = json.load(f)
    print(json.dumps(large.evaluate_local(job)))
