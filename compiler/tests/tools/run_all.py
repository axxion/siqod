#!/usr/bin/env python3
"""The whole test suite with several test binaries at once.

`cargo test` runs one test binary after another. This builds them all (`cargo test --no-run`), builds the compiler under test
once, then runs the same binaries side by side, the longest first, and afterwards, one at a time, those that measure how long
something takes (`SERIAL`). Every test of every binary runs, as with `cargo test`: the summary counts them, and `--list` prints
their names without running them, to compare with `cargo test --release -- --list`.

    python compiler/tests/tools/run_all.py                    # everything
    python compiler/tests/tools/run_all.py --jobs 4           # fewer binaries at once (a smaller machine)
    python compiler/tests/tools/run_all.py cli spec           # only these binaries
    python compiler/tests/tools/run_all.py --list             # the names of the tests

The environment is passed on (`SIQ_SEED`, `SIQ`, `SIQOD_TEST_TMP`). The log of each binary is in `compiler/target/run_all/`;
the exit status is 1 when a test failed, a binary did not end in time or ended without a result.

A test that leaves something out for want of a tool passes and prints why (`skipped: no Python`). `cargo test` does not show what a
passed test prints; the binaries run here with `--show-output`, and the summary counts the tests that said so and lists the reasons.
"""

import argparse
import concurrent.futures
import json
import os
import re
import signal
import subprocess
import sys
import threading
import time
from pathlib import Path

COMPILER = Path(__file__).resolve().parents[2]
LOGS = COMPILER / "target" / "run_all"

# Binaries with a test that asserts how long something takes, or how one time compares with another, or whose recorded output depends on
# when threads and sockets get their turn (cancel, contain, determinism, h2, shutdown, traps: each has failed on a loaded machine): run alone, after the rest.
# (A limit of tens of seconds around work of a moment only ends a hang or tells linear from quadratic: such a test stays with the others. `ctcheck` compiles
# the library within its 20 s, so it does not.)
SERIAL = ["audio_win", "bench", "bigint_text", "bytes_speed", "cancel", "contain", "crossing", "determinism", "fixed_clock_sockets", "h2", "http_hardening", "intervals_scale",
          "native", "notify", "proc_capture", "proc_spawn", "proc_talk", "quadratic", "shared_conns", "shutdown", "spawn_thread",
          "str_append", "task", "text_speed", "traps", "yield_timers"]
# Single tests of the same kind in a binary too long to run alone as a whole: left out of the run beside the others, run by name after it.
# (`detached_threads_..` starts 160 threads a run against a limit of 60 s: well under a second on a free machine, many seconds on a loaded one)
ALONE = {
    "art": ["the_baked_sprite_cache_holds"],
    "cli": ["run_prints_what_was_recorded_on_hand_written_programs"],
    "ctcheck": ["the_secret_handling_code_of_std_crypto_has_no_finding"],
    "fake_vs_real": ["every_pair_of_the_table_is_equal_or_pinned_with_its_reason"],
    "fastcrypto": ["the_interpreter_runs_the_kernels"],
    "fs_atomic": ["write_atomic_waits_for_a_held_target_and_not_for_a_hopeless_one"],
    "hashes": ["the_switch_of_the_sha_instructions_works"],
    "job_pool": ["poll_never_waits_for_a_running_or_a_queued_job", "the_frame_loop_of_the_example_stays_under_a_frame"],
    "lost_err": ["detached_threads_give_their_places_back"],
    "mcp": ["run_and_test_stop_at_the_time_limit"],
    "net_limits": ["get_within_is_a_deadline_for_the_whole_exchange"],
    "security": ["a_child_does_not_inherit_the_sockets_of_its_parent"],
    "shipped": ["udp_sockets_on_the_loopback_interface"],
    "sim": ["writes_into_a_big_memory_file_cost_the_bytes_written"],
    "tls_hybrid": ["the_hybrid_handshake_costs_what_was_measured"],
    "window": ["a_window_shows_its_surface_and_answers_events"],
}

# The order of the first run on a machine (a later run goes by the times of the one before).
LONG = ["open_member_bounds", "robust", "fuzz_native", "regcheck", "native_test", "cli", "mcp"]

# What a test prints when it leaves out all or a part of its work.
LEFT_OUT = re.compile(r"^(?:\w+: )?skipped\b|: skipped\b|\bskipped(?: \(|$)|\bnot run\b|\bis not checked\b")

# Run first and alone, so that the others find the compiler under test built: it has one quick test that asks for it.
PRIME = "linetables"

children = set()
lock = threading.Lock()


def build(cargo_args, jobs):
    """Builds the test binaries and gives `{name: path}`."""
    cmd = ["cargo", "test", "--release", "--no-run", "--message-format=json", "-j", str(jobs)] + cargo_args
    run = subprocess.run(cmd, cwd=COMPILER, stdout=subprocess.PIPE, text=True, encoding="utf-8")
    if run.returncode != 0:
        sys.exit("run_all: the test binaries did not build")
    found = {}
    for line in run.stdout.splitlines():
        message = json.loads(line)
        if message.get("reason") == "compiler-artifact" and message.get("executable") and message["profile"]["test"]:
            found[message["target"]["name"]] = message["executable"]
    return found


def check_lists():
    """Ends the run when `SERIAL` or `ALONE` names something that is not there: it would run beside the others without a word."""
    for name in SERIAL + list(ALONE):
        source = COMPILER / "tests" / (name + ".rs")
        text = source.read_text(encoding="utf-8") if source.exists() else sys.exit("run_all: no tests/%s.rs (SERIAL, ALONE)" % name)
        for test in ALONE.get(name, []):
            if not re.search(r"^fn %s\(" % test, text, re.M):
                sys.exit("run_all: no test %s in tests/%s.rs (ALONE)" % (test, name))


def kill(child):
    """Ends a binary this script started, and everything that binary started."""
    if os.name == "nt":
        subprocess.run(["taskkill", "/F", "/T", "/PID", str(child.pid)], capture_output=True)
    else:
        try:
            os.killpg(child.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass


def left_out(text, binary):
    """The tests of a log that passed and said they left something out: `{reason: [binary::test, ..]}`."""
    failed = set(re.findall(r"^test (\S+)(?: - .*)? \.\.\. FAILED", text, re.M))
    # `---- name stdout ----`, what the test printed, up to the next one or the list of names that follows
    parts = re.split(r"^---- (\S+) stdout ----$", text, flags=re.M)
    said = {}
    for test, printed in zip(parts[1::2], parts[2::2]):
        if test in failed:
            continue
        for line in re.split(r"^(?:successes|failures):$", printed, flags=re.M)[0].splitlines():
            # (without the scratch directory of the test: one reason is one line of the summary)
            line = re.sub(r"\S*[/\\]siqod-\S+", "(scratch)", line.strip())
            if LEFT_OUT.search(line):
                tests = said.setdefault(line, [])
                if binary + "::" + test not in tests:
                    tests.append(binary + "::" + test)
    return said


def run_one(name, exe, extra, limit, log_name=None):
    """Runs one binary to its log: `(name, seconds, passed, failed, ignored, what went wrong or None, what was left out)`."""
    log = LOGS / ((log_name or name) + ".log")
    env = dict(os.environ, CARGO_MANIFEST_DIR=str(COMPILER))
    # Less than `--timeout`, so that a program that hangs fails its test with a message and does not end the whole binary.
    env.setdefault("SIQ_TEST_LIMIT", "1800")
    start = time.monotonic()
    with open(log, "wb") as out:
        child = subprocess.Popen([exe, "--show-output"] + extra, cwd=COMPILER, env=env, stdout=out, stderr=subprocess.STDOUT,
                                 stdin=subprocess.DEVNULL, start_new_session=os.name != "nt")
        with lock:
            children.add(child)
        wrong = None
        try:
            child.wait(timeout=limit)
        except subprocess.TimeoutExpired:
            kill(child)
            child.wait()
            wrong = "did not end in %d s" % limit
        finally:
            with lock:
                children.discard(child)
    seconds = time.monotonic() - start
    text = log.read_text(encoding="utf-8", errors="replace")
    results = re.findall(r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored", text, re.M)
    # (the last one: a test may print the output of a test run of its own)
    passed, failed, ignored = (int(n) for n in results[-1]) if results else (0, 0, 0)
    if wrong is None and (child.returncode != 0 or not results):
        wrong = "exit status %s" % child.returncode
    said = left_out(text, name)
    skipping = len({t for tests in said.values() for t in tests})
    print("%7.1f s  %-24s %d passed%s, %d failed, %d ignored%s" % (seconds, name, passed, " (%d left something out)" % skipping if skipping else "",
                                                                   failed, ignored, "  <-- " + wrong if wrong else ""), flush=True)
    return (log_name or name, seconds, passed, failed, ignored, wrong, said)


def main():
    cores = os.cpu_count() or 4
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("names", nargs="*", help="only these test binaries")
    parser.add_argument("--jobs", type=int, default=max(1, min(6, cores // 4)), help="test binaries at once (default: %(default)s)")
    parser.add_argument("--test-threads", type=int, default=max(2, cores // 4), help="threads of each binary that runs beside others (default: %(default)s)")
    parser.add_argument("--build-jobs", type=int, default=cores, help="cargo's -j (default: %(default)s)")
    parser.add_argument("--timeout", type=int, default=3600, help="seconds one binary may run (default: %(default)s)")
    parser.add_argument("--no-default-features", action="store_true", help="the quick group, as with cargo")
    parser.add_argument("--list", action="store_true", help="print `binary::test` of every test and run none")
    args = parser.parse_args()

    check_lists()
    started = time.monotonic()
    LOGS.mkdir(parents=True, exist_ok=True)
    binaries = build(["--no-default-features"] if args.no_default_features else [], args.build_jobs)
    unknown = [n for n in args.names if n not in binaries]
    if unknown:
        sys.exit("run_all: no test binary named " + ", ".join(unknown))
    names = sorted(args.names or binaries)

    if args.list:
        lines = []
        for name in names:
            run = subprocess.run([binaries[name], "--list"], cwd=COMPILER, capture_output=True, text=True, encoding="utf-8", check=True)
            lines += ["%s::%s" % (name, l[:-len(": test")]) for l in run.stdout.splitlines() if l.endswith(": test")]
        print("\n".join(sorted(lines)))
        print("%d tests in %d binaries" % (len(lines), len(names)), file=sys.stderr)
        return

    record = LOGS / "times.json"
    try:
        times = json.loads(record.read_text())
    except (OSError, ValueError):
        times = {}

    def longest_first(name):
        return (-times.get(name, 0), LONG.index(name) if name in LONG else len(LONG), name)

    results = []
    try:
        if PRIME in names:
            results.append(run_one(PRIME, binaries[PRIME], [], args.timeout))
        beside = sorted((n for n in names if n not in SERIAL and n != PRIME), key=longest_first)
        with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
            extra = ["--test-threads", str(args.test_threads)]
            def side_by_side(n):
                left_out = [a for test in ALONE.get(n, []) for a in ("--skip", test)]
                return run_one(n, binaries[n], extra + left_out + (["--exact"] if left_out else []), args.timeout)

            results += list(pool.map(side_by_side, beside))
        for name in (n for n in SERIAL if n in names):
            results.append(run_one(name, binaries[name], [], args.timeout))
        for name in (n for n in ALONE if n in names):
            results.append(run_one(name, binaries[name], ALONE[name] + ["--exact"], args.timeout, name + "-alone"))
    except KeyboardInterrupt:
        with lock:
            for child in list(children):
                kill(child)
        raise

    times.update({r[0]: round(r[1], 1) for r in results})
    record.write_text(json.dumps(times, indent=1, sort_keys=True))
    bad = [r for r in results if r[5]]
    said = {}
    for r in results:
        for line, tests in r[6].items():
            said.setdefault(line, []).extend(tests)
    if said:
        print("\nleft out, in whole or in part (these tests passed):")
        for line, tests in sorted(said.items(), key=lambda e: (-len(e[1]), e[0])):
            print("%5d  %s\n       %s" % (len(tests), line[:300], ", ".join(tests)))
    print("\n%d tests left something out" % len({t for tests in said.values() for t in tests}))
    print("%d binaries: %d passed, %d failed, %d ignored, %.0f s" % (
        len(names), sum(r[2] for r in results), sum(r[3] for r in results), sum(r[4] for r in results),
        time.monotonic() - started))
    for r in bad:
        print("FAILED %s (%s): %s" % (r[0], r[5], LOGS / (r[0] + ".log")))
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
