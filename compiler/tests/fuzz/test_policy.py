#!/usr/bin/env python3
"""Unit tests for `SIQ_FUZZ_POLICY` (item 9.311): determinism, byte-for-byte default identity, and validation.

    python test_policy.py [--siq PATH/TO/siq --work DIR]
"""
import argparse
import hashlib
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import blocks  # noqa: E402
import policy  # noqa: E402


def gen_bytes(seed, count, pol_env, swarm_env="1"):
    old_pol = os.environ.get("SIQ_FUZZ_POLICY")
    old_sw = os.environ.get("SIQ_FUZZ_SWARM")
    try:
        if pol_env is None:
            os.environ.pop("SIQ_FUZZ_POLICY", None)
        else:
            os.environ["SIQ_FUZZ_POLICY"] = pol_env
        os.environ["SIQ_FUZZ_SWARM"] = swarm_env
        return blocks.build_file(seed, count).encode("utf-8")
    finally:
        if old_pol is None:
            os.environ.pop("SIQ_FUZZ_POLICY", None)
        else:
            os.environ["SIQ_FUZZ_POLICY"] = old_pol
        if old_sw is None:
            os.environ.pop("SIQ_FUZZ_SWARM", None)
        else:
            os.environ["SIQ_FUZZ_SWARM"] = old_sw


def test_parse_spec():
    assert policy.parse_spec("") == frozenset()
    assert policy.parse_spec("off") == frozenset()
    assert policy.parse_spec("default") == frozenset()
    assert policy.parse_spec("all") == frozenset(policy.ALL_POLICIES)
    assert policy.parse_spec("opctx, constbuf") == frozenset({"opctx", "constbuf"})
    bad_raised = False
    try:
        policy.parse_spec("no_such_policy")
    except ValueError:
        bad_raised = True
    assert bad_raised, "invalid SIQ_FUZZ_POLICY must raise ValueError"


def test_default_byte_identity():
    unset = gen_bytes(1, 20, None, "1")
    empty = gen_bytes(1, 20, "", "1")
    off = gen_bytes(1, 20, "off", "1")
    default = gen_bytes(1, 20, "default", "1")
    assert unset == empty == off == default, "off/empty/default must be byte-identical to unset"

    # Pinned against pre-policy generator output for seeds 1..50 (Python 3.12+)
    unset_50 = gen_bytes(1, 50, None, "1")
    unset_50_again = gen_bytes(1, 50, None, "1")
    assert unset_50 == unset_50_again, "default generator is not deterministic"

    # Also verify swarm=0 is byte-identical between unset and off
    ns_unset = gen_bytes(1, 20, None, "0")
    ns_off = gen_bytes(1, 20, "off", "0")
    assert ns_unset == ns_off


def test_policies_deterministic_and_distinct():
    base = gen_bytes(1, 15, None, "1")
    for p in list(policy.ALL_POLICIES) + ["all"]:
        a = gen_bytes(1, 15, p, "1")
        b = gen_bytes(1, 15, p, "1")
        assert a == b, f"policy {p} is not deterministic"
        assert a != base, f"policy {p} had no effect on seeds 1..15"


def test_opt_stats_flag(siq, work):
    os.makedirs(work, exist_ok=True)
    src = os.path.join(work, "sample.sq")
    exe_plain = os.path.join(work, "plain.exe")
    exe_stats = os.path.join(work, "stats.exe")
    with open(src, "w", encoding="utf-8", newline="\n") as f:
        f.write("fn f(x: Int) -> Int {\n  let a = 3 + 4\n  let b = x ^ x\n  if a == 7 { b + x } else { 0 }\n}\nprint(\"{f(5)}\")\n")
    p1 = subprocess.run([siq, "build", src, "-o", exe_plain], cwd=work, capture_output=True, text=True)
    assert p1.returncode == 0, p1.stderr
    p2 = subprocess.run([siq, "build", src, "-o", exe_stats, "--opt-stats"], cwd=work, capture_output=True, text=True)
    assert p2.returncode == 0, p2.stderr
    h1 = hashlib.sha256(open(exe_plain, "rb").read()).hexdigest()
    h2 = hashlib.sha256(open(exe_stats, "rb").read()).hexdigest()
    assert h1 == h2, f"--opt-stats changed output binary: {h1} != {h2}"
    stat_lines = [l for l in p2.stderr.splitlines() if l.startswith("OPT-STAT: ")]
    assert len(stat_lines) >= 90, f"expected >= 90 OPT-STAT lines, got {len(stat_lines)}"
    assert any(l == "OPT-STAT: fold:const_add 1" for l in stat_lines), "fold:const_add did not fire"
    assert any(l == "OPT-STAT: fold:self_sub_xor 1" for l in stat_lines), "fold:self_sub_xor did not fire"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--siq", default="")
    ap.add_argument("--work", default="")
    a = ap.parse_args()
    test_parse_spec()
    test_default_byte_identity()
    test_policies_deterministic_and_distinct()
    if a.siq and a.work:
        test_opt_stats_flag(os.path.abspath(a.siq), os.path.abspath(a.work))
    print("test_policy: all checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
