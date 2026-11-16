"""Runs one job of harness.py inside WSL (Linux): `python3 wsl_worker.py job.json` prints the result as one JSON line.

Used for Go, which is installed in WSL only (golang-go from apt). The job file is written by harness.evaluate_wsl.
"""
import json
import sys

import harness

if __name__ == "__main__":
    with open(sys.argv[1], encoding="utf-8") as f:
        job = json.load(f)
    print(json.dumps(harness.evaluate_local(job)))
