"""Static hot-loop codegen comparison: Siqod vs Rust (no timing).

Compiles paired Siqod (.sq) and Rust (.rs) kernels, disassembles them via
`objdump -d -M intel`, detects each kernel's hot natural loop using CFG
dominator analysis, and reports deterministic static metrics:
  - insns: non-nop static instructions in the hot loop
  - mem:   memory-access instructions (excluding `lea` and `nop`)
  - mov:   data-movement instructions (`mov*`, `vmov*`, `cmov*`, `xchg`)
  - vec:   packed SIMD/vector instructions (excluding scalar `*sd`/`*ss`
           and self-xor register zeroing)

Usage (standard library only, works with `python -I`):
    python -I bench/perf/static_gap.py
    python -I bench/perf/static_gap.py --before default --after all
    python -I bench/perf/static_gap.py --before default --after vecx,iv --md
    python -I bench/perf/static_gap.py --dump-loop 06_f64_dot --after all
    python -I bench/perf/static_gap.py --json out.json
"""

from collections import defaultdict
import argparse
import json
import os
import re
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
DEFAULT_KERNELS_DIR = os.path.join(HERE, "static_kernels")

# Speed-switch specifications supported by --before and --after.
# Each entry maps a short switch name to (env_overrides, extra_cli_args).
SPEED_SWITCHES = {
    "default": ({}, []),
    "vecx": ({"SIQ_VECX": "1"}, []),
    "tail": ({"SIQ_TAIL": "1"}, []),
    "iv": ({"SIQ_IV": "1"}, []),
    "flat": ({}, ["--flat-lists"]),
    "all": (
        {"SIQ_VECX": "1", "SIQ_TAIL": "1", "SIQ_IV": "1"},
        ["--flat-lists"],
    ),
}

MANAGED_ENV_KEYS = ("SIQ_VECX", "SIQ_TAIL", "SIQ_IV", "SIQ_FLAT_LISTS")

FUNC_RE = re.compile(r"^([0-9a-fA-F]+)\s+<([^>]+)>:\s*$")
INSN_RE = re.compile(
    r"^\s*([0-9a-fA-F]+):\s+((?:[0-9a-fA-F]{2}\s+)+)\s*([a-zA-Z0-9_.]+)(?:\s+(.*))?$"
)
HEX_ADDR_RE = re.compile(r"^(?:0x)?([0-9a-fA-F]+)(?:\s|<|$)")

UNCOND_JMPS = {"jmp", "jmpq"}
COND_JMPS = {
    "je", "jz", "jne", "jnz", "jl", "jnge", "jle", "jng",
    "jg", "jnle", "jge", "jnl", "ja", "jnbe", "jae", "jnb",
    "jb", "jnae", "jbe", "jna", "jo", "jno", "js", "jns",
    "jp", "jpe", "jnp", "jpo", "jrcxz", "jecxz", "jcxz",
    "loop", "loope", "loopne",
}
TERMINATORS = {"ret", "retq", "ud2", "int3"}

# Packed SIMD mnemonics (excluding scalar *sd/*ss and scalar integer moves).
PACKED_FP_RE = re.compile(
    r"^v?(?:add|sub|mul|div|sqrt|rcp|rsqrt|max|min|and|andn|or|xor|cmp|"
    r"shuf|unpckl|unpckh|hadd|hsub|addsub|dp|blend|round|fmadd|fmsub|"
    r"fnmadd|fnmsub|mova|movu|movnt|movl|movh|movddup|movshdup|movsldup|"
    r"broadcast|gather|scatter|cvt)[a-z0-9]*(?:pd|ps)$"
)
PACKED_INT_RE = re.compile(
    r"^v?(?:padd|psub|pmul|pmadd|pand|por|pxor|psll|psrl|psra|pcmpeq|"
    r"pcmpgt|pmin|pmax|pshuf|punpck|pack|pmov|pblend|pabs|psign|pavg|"
    r"psad|phadd|phsub|palignr|pinsr|pextr|ptest|movdqa|movdqu|lddqu|"
    r"pbroadcast|pgather|vinsert|vextract|vperm|vblend|vbroadcast)[a-z0-9]*$"
)


def parse_profile(spec):
    """Parse a comma-separated speed-switch profile into (label, env_dict, cli_args)."""
    tokens = [t.strip().lower() for t in spec.split(",") if t.strip()]
    if not tokens:
        return "default", {}, []
    env_add = {}
    cli_add = []
    for tok in tokens:
        if tok not in SPEED_SWITCHES:
            valid = ", ".join(sorted(SPEED_SWITCHES))
            raise ValueError(f"unknown speed switch {tok!r}; expected one of: {valid}")
        e, c = SPEED_SWITCHES[tok]
        env_add.update(e)
        for flag in c:
            if flag not in cli_add:
                cli_add.append(flag)
    return "+".join(tokens), env_add, cli_add


def find_siq(explicit):
    """Locate the siq compiler executable inside the repository."""
    if explicit:
        return os.path.abspath(explicit)
    ext = ".exe" if os.name == "nt" else ""
    cand = os.path.join(REPO, "bin", "siq" + ext)
    if os.path.exists(cand):
        return cand
    found = shutil.which("siq")
    if found:
        return found
    raise FileNotFoundError(f"siq compiler not found at {cand}")


def win_to_wsl(path):
    """Convert a Windows absolute path (e.g. D:\\a\\b) to /mnt/d/a/b."""
    p = os.path.abspath(path).replace("\\", "/")
    if len(p) >= 2 and p[1] == ":":
        return f"/mnt/{p[0].lower()}{p[2:]}"
    return p


def batch_disassemble(pairs, work_dir, use_wsl):
    """Disassemble [(bin_path, dis_path), ...] with `objdump -d -M intel`."""
    if not pairs:
        return
    if not use_wsl:
        for bin_path, dis_path in pairs:
            r = subprocess.run(
                ["objdump", "-d", "-M", "intel", bin_path],
                capture_output=True,
                text=True,
            )
            if r.returncode != 0:
                raise RuntimeError(f"objdump failed on {bin_path}: {r.stderr.strip()}")
            with open(dis_path, "w", encoding="utf-8", newline="\n") as f:
                f.write(r.stdout)
        return

    # On Windows, run one WSL bash script for all binaries to avoid per-file startup overhead.
    script_path = os.path.join(work_dir, "disasm_batch.sh")
    lines = ["#!/usr/bin/env bash", "set -e"]
    for bin_path, dis_path in pairs:
        wb = win_to_wsl(bin_path)
        wd = win_to_wsl(dis_path)
        lines.append(f'objdump -d -M intel "{wb}" > "{wd}"')
    with open(script_path, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    env = os.environ.copy()
    env["MSYS_NO_PATHCONV"] = "1"
    r = subprocess.run(
        ["wsl", "-d", "Ubuntu", "--", "bash", win_to_wsl(script_path)],
        capture_output=True,
        text=True,
        env=env,
    )
    if r.returncode != 0:
        raise RuntimeError(f"WSL objdump batch failed: {r.stderr.strip()}")


def parse_disassembly(text):
    """Parse `objdump -d -M intel` text into {func_name: [insn_dict, ...]}."""
    funcs = {}
    cur_name = None
    cur_insns = None
    for line in text.splitlines():
        m = FUNC_RE.match(line)
        if m:
            cur_name = m.group(2)
            cur_insns = []
            # If duplicate section symbol names exist, keep the non-empty one or disambiguate.
            if cur_name in funcs:
                cur_name = f"{cur_name}@{m.group(1)}"
            funcs[cur_name] = cur_insns
            continue
        if cur_insns is None:
            continue
        im = INSN_RE.match(line)
        if im:
            addr = int(im.group(1), 16)
            mnem = im.group(3).lower()
            ops = (im.group(4) or "").strip()
            # Strip trailing `# ...` comments added by objdump.
            if "#" in ops:
                ops_clean = ops.split("#", 1)[0].strip()
            else:
                ops_clean = ops
            cur_insns.append(
                {
                    "addr": addr,
                    "mnem": mnem,
                    "ops": ops_clean,
                    "raw": line.strip(),
                }
            )
    return funcs


def select_function(funcs, lang):
    """Select the target kernel function (falling back to main if inlined)."""
    if lang == "siqod":
        if "kernel" in funcs and funcs["kernel"]:
            return "kernel", funcs["kernel"]
        if "main" in funcs and funcs["main"]:
            return "main", funcs["main"]
    else:
        # Rust v0 mangling: `_RNvCs<hash>_<crate>6kernel` or legacy `*6kernel17h*`.
        cands = []
        for name, insns in funcs.items():
            if not insns:
                continue
            if name == "kernel":
                return name, insns
            if ("6kernel" in name or "::kernel" in name) and "vtable" not in name and "closure" not in name:
                cands.append((len(name), name, insns))
        if cands:
            cands.sort(key=lambda x: x[0])
            return cands[0][1], cands[0][2]
        for name, insns in funcs.items():
            if insns and (name == "main" or name.endswith("4main") or "4main17h" in name):
                return name, insns
    # Last resort: largest function in the object.
    best = max(funcs.items(), key=lambda kv: len(kv[1]))
    return best[0], best[1]


def is_nop(insn):
    """Return True for pure alignment/padding instructions."""
    m = insn["mnem"]
    ops = insn["ops"]
    if m in ("nop", "data16", "cs", "nopw", "nopl"):
        return True
    if m.startswith("nop"):
        return True
    if m == "xchg" and ops.replace(" ", "") in ("ax,ax", "eax,eax", "rax,rax"):
        return True
    return False


def is_mem(insn):
    """Return True if instruction accesses memory (has `[...]` operand, excluding `lea`, `nop`, and `<sym>`)."""
    if is_nop(insn):
        return False
    m = insn["mnem"]
    if m == "lea" or m.startswith("prefetch"):
        return False
    # Strip `<symbol+offset>` annotations (e.g. `<List.map[Str, Str]+0x3f0>`) before checking for `[...]`.
    ops_no_sym = re.sub(r"<[^>]*>", "", insn["ops"])
    return "[" in ops_no_sym


def is_mov(insn):
    """Return True for register/memory move instructions."""
    if is_nop(insn):
        return False
    m = insn["mnem"]
    return m.startswith("mov") or m.startswith("vmov") or m.startswith("cmov") or m == "xchg"


def is_vec(insn):
    """Return True for packed SIMD/vector instructions (not scalar FP, self-xor zeroing, or reg-reg movaps/movapd)."""
    if is_nop(insn):
        return False
    m = insn["mnem"]
    ops = insn["ops"]
    # Compilers use reg-to-reg `movaps`/`movapd` for scalar float register copies (shorter than movsd/movss).
    if m in ("movaps", "movapd", "vmovaps", "vmovapd") and "[" not in ops:
        return False
    # Exclude self-xor register zeroing like `xorps xmm0, xmm0` / `pxor xmm0, xmm0`.
    if m in ("xorps", "xorpd", "pxor", "vxorps", "vxorpd", "vpxor"):
        parts = [p.strip() for p in ops.split(",")]
        if len(parts) == 2 and parts[0] == parts[1]:
            return False
        if len(parts) == 3 and parts[1] == parts[2]:
            return False
    if PACKED_FP_RE.match(m) or PACKED_INT_RE.match(m):
        return True
    return False


def is_vec_arith(insn):
    """Return True for packed SIMD compute instructions (excluding pure vector moves)."""
    return is_vec(insn) and not is_mov(insn)


def parse_branch_target(insn):
    """Extract numeric jump target address from a direct branch instruction, or None."""
    m = insn["mnem"]
    if m not in UNCOND_JMPS and m not in COND_JMPS:
        return None
    ops = insn["ops"]
    # Indirect jumps (`jmp rax`, `jmp QWORD PTR [...]`) have no static target.
    if ops.startswith("*") or "[" in ops:
        return None
    hm = HEX_ADDR_RE.match(ops)
    if not hm:
        return None
    try:
        return int(hm.group(1), 16)
    except ValueError:
        return None


def analyze_hot_loop(insns, func_name):
    """Build CFG, find natural loops via dominators, and return metrics for the hot loop."""
    if not insns:
        return {
            "func": func_name,
            "loop_kind": "empty",
            "loop_depth": 0,
            "num_loops": 0,
            "insns": 0,
            "mem": 0,
            "mov": 0,
            "vec": 0,
            "start_addr": 0,
            "end_addr": 0,
            "loop_insns": [],
        }

    addr_to_idx = {ins["addr"]: i for i, ins in enumerate(insns)}
    n = len(insns)

    # Step 1: Identify basic block leaders.
    leaders = {0}
    for i, ins in enumerate(insns):
        m = ins["mnem"]
        tgt = parse_branch_target(ins)
        if tgt is not None and tgt in addr_to_idx:
            leaders.add(addr_to_idx[tgt])
        if m in UNCOND_JMPS or m in COND_JMPS or m in TERMINATORS:
            if i + 1 < n:
                leaders.add(i + 1)

    sorted_leaders = sorted(leaders)
    idx_to_block = {}
    blocks = []
    for b_id, start in enumerate(sorted_leaders):
        end = sorted_leaders[b_id + 1] if b_id + 1 < len(sorted_leaders) else n
        blocks.append((start, end))
        for idx in range(start, end):
            idx_to_block[idx] = b_id

    num_b = len(blocks)
    succs = [[] for _ in range(num_b)]
    preds = [[] for _ in range(num_b)]

    # Step 1b: Identify cold noreturn panic stubs (blocks entered only by trap branches
    # and ending in `call` directly before another leader, with no return jump).
    trap_jmps = {"jae", "jnb", "jo", "je", "jz", "jb", "jnae", "jl", "jge"}
    non_trap_incoming = [False] * num_b
    trap_incoming = [False] * num_b
    for b_id, (start, end) in enumerate(blocks):
        last = insns[end - 1]
        m = last["mnem"]
        tgt = parse_branch_target(last)
        if m in COND_JMPS:
            if tgt is not None and tgt in addr_to_idx:
                tb = idx_to_block[addr_to_idx[tgt]]
                if m in trap_jmps:
                    trap_incoming[tb] = True
                else:
                    non_trap_incoming[tb] = True
            if b_id + 1 < num_b:
                non_trap_incoming[b_id + 1] = True
        elif m in UNCOND_JMPS:
            if tgt is not None and tgt in addr_to_idx:
                non_trap_incoming[idx_to_block[addr_to_idx[tgt]]] = True
        elif m not in TERMINATORS:
            if b_id + 1 < num_b:
                non_trap_incoming[b_id + 1] = True

    for b_id, (start, end) in enumerate(blocks):
        last = insns[end - 1]
        m = last["mnem"]
        tgt = parse_branch_target(last)
        if m in UNCOND_JMPS:
            if tgt is not None and tgt in addr_to_idx:
                succs[b_id].append(idx_to_block[addr_to_idx[tgt]])
        elif m in COND_JMPS:
            if tgt is not None and tgt in addr_to_idx:
                succs[b_id].append(idx_to_block[addr_to_idx[tgt]])
            if b_id + 1 < num_b:
                succs[b_id].append(b_id + 1)
        elif m in TERMINATORS:
            pass
        elif m == "call" and trap_incoming[b_id] and not non_trap_incoming[b_id]:
            # Noreturn panic stub (bounds/overflow/div0): do not fall through into next stub.
            pass
        else:
            if b_id + 1 < num_b:
                succs[b_id].append(b_id + 1)
        # Deduplicate while preserving order.
        seen = set()
        dedup = []
        for s in succs[b_id]:
            if s not in seen:
                seen.add(s)
                dedup.append(s)
        succs[b_id] = dedup
        for s in dedup:
            preds[s].append(b_id)

    # Step 2: Reachability from entry block 0.
    reachable = set()
    stack = [0]
    while stack:
        b = stack.pop()
        if b in reachable:
            continue
        reachable.add(b)
        for s in succs[b]:
            if s not in reachable:
                stack.append(s)

    # Step 3: Iterative dominator computation on reachable blocks.
    all_reach = set(reachable)
    dom = {b: (set([0]) if b == 0 else set(all_reach)) for b in reachable}
    changed = True
    while changed:
        changed = False
        for b in sorted(reachable):
            if b == 0:
                continue
            rpreds = [p for p in preds[b] if p in reachable]
            if not rpreds:
                new_d = {b}
            else:
                new_d = set(dom[rpreds[0]])
                for p in rpreds[1:]:
                    new_d &= dom[p]
                new_d.add(b)
            if new_d != dom[b]:
                dom[b] = new_d
                changed = True

    # Step 4: Natural loops from back-edges u -> h where h dominates u.
    header_bodies = defaultdict(set)
    header_backedges = defaultdict(set)
    for u in reachable:
        for h in succs[u]:
            if h in dom[u]:
                header_backedges[h].add(u)
                body = {h, u}
                work = [u] if u != h else []
                while work:
                    curr = work.pop()
                    for p in preds[curr]:
                        if p in reachable and p not in body:
                            body.add(p)
                            work.append(p)
                header_bodies[h] |= body

    def count_metrics(selected_insns, cold_count=0):
        kept = [ins for ins in selected_insns if not is_nop(ins)]
        return {
            "insns": len(kept),
            "mem": sum(1 for ins in kept if is_mem(ins)),
            "mov": sum(1 for ins in kept if is_mov(ins)),
            "vec": sum(1 for ins in kept if is_vec(ins)),
            "cold": cold_count,
            "start_addr": kept[0]["addr"] if kept else 0,
            "end_addr": kept[-1]["addr"] if kept else 0,
            "loop_insns": kept,
        }

    # Step 5: Handle loop-free functions (e.g., non-TCO tail recursion).
    if not header_bodies:
        has_self_call = any(
            ins["mnem"] == "call" and (f"<{func_name}>" in ins["ops"] or ins["ops"].startswith(f"{insns[0]['addr']:x}"))
            for ins in insns
        )
        m = count_metrics(insns)
        m.update(
            {
                "func": func_name,
                "loop_kind": "self_call_no_loop" if has_self_call else "fn_no_loop",
                "loop_depth": 0,
                "num_loops": 0,
            }
        )
        return m

    # Step 6: Compute nesting depth and select the hot innermost loop.
    # Split each natural loop into its in-line hot body (blocks between header and
    # the primary backward branch) and any out-of-line cold slow-path stubs (such as
    # Copy-On-Write list copy stubs placed after the loop that jump back to resume).
    loops = []
    items = list(header_bodies.items())
    for h, body in items:
        depth = sum(1 for h2, body2 in items if h2 != h and body < body2)
        h_addr = insns[blocks[h][0]]["addr"]
        back_end_addr = max(insns[blocks[u][1] - 1]["addr"] for u in header_backedges[h])
        hot_insns = []
        cold_insns = []
        for b_id in sorted(body):
            s, e = blocks[b_id]
            b_start_addr = insns[s]["addr"]
            if h_addr <= b_start_addr <= back_end_addr:
                hot_insns.extend(insns[s:e])
            else:
                cold_insns.extend(insns[s:e])
        cold_kept = sum(1 for ins in cold_insns if not is_nop(ins))
        sel = hot_insns if hot_insns else cold_insns
        metrics = count_metrics(sel, cold_count=cold_kept)
        has_vec_arith = any(is_vec_arith(ins) for ins in metrics["loop_insns"])
        loops.append((depth, has_vec_arith, h_addr, metrics))

    max_depth = max(x[0] for x in loops)
    deepest = [x for x in loops if x[0] == max_depth]
    # Prefer loops with packed SIMD compute (excludes pure movdqu memcpy drain loops
    # and selects vectorized main loops over scalar fallback/epilogue loops in both compilers).
    # For scalar ties: inside `kernel` pick earliest header; in `main` fallback pick latest (after setup).
    if func_name == "main":
        deepest.sort(key=lambda x: (x[1], x[2]), reverse=True)
    else:
        deepest.sort(key=lambda x: (not x[1], x[2]))
    chosen_depth, _, _, chosen = deepest[0]
    chosen.update(
        {
            "func": func_name,
            "loop_kind": "natural_loop",
            "loop_depth": chosen_depth + 1,
            "num_loops": len(loops),
        }
    )
    return chosen


def build_siqod(siq_bin, sq_path, out_path, env_add, cli_add):
    """Compile a Siqod file for x86-64 Linux ELF with debug symbols (-g)."""
    env = os.environ.copy()
    for k in MANAGED_ENV_KEYS:
        env.pop(k, None)
    env.update(env_add)
    cmd = [siq_bin, "build", "-g", "--target", "linux"] + list(cli_add) + [sq_path, "-o", out_path]
    r = subprocess.run(cmd, capture_output=True, text=True, env=env)
    if r.returncode != 0:
        raise RuntimeError(f"siq build failed on {sq_path}: {(r.stdout + r.stderr).strip()}")


def build_rust(rustc_bin, rs_path, out_path):
    """Compile a Rust file at -O to a relocatable object file for disassembly."""
    cmd = [rustc_bin, "-O", "--emit=obj", "-o", out_path, rs_path]
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode != 0:
        raise RuntimeError(f"rustc -O failed on {rs_path}: {(r.stdout + r.stderr).strip()}")


def fmt_ratio(a, b):
    if b <= 0:
        return "-"
    return f"{a / b:.2f}x"


def fmt_delta(after, before):
    d = after - before
    if d == 0:
        return "0"
    return f"{d:+d}"


def print_table(results, before_label, after_label, md=False):
    """Print the static comparison table and before/after diff summary."""
    same_profile = before_label == after_label
    if md:
        if same_profile:
            print(f"| Kernel | Siq({before_label}) insn/mem/mov/vec | Rust insn/mem/mov/vec | Ratio (Siq/Rust) | Loop |")
            print("| --- | ---: | ---: | ---: | --- |")
        else:
            print(
                f"| Kernel | Siq({before_label}) i/m/mv/v | Siq({after_label}) i/m/mv/v | Delta (i/m/mv/v) "
                f"| Rust i/m/mv/v | Ratio({before_label}) | Ratio({after_label}) |"
            )
            print("| --- | ---: | ---: | ---: | ---: | ---: | ---: |")
        for r in results:
            b = r["before"]
            a = r["after"]
            rs = r["rust"]
            bs = f"{b['insns']}/{b['mem']}/{b['mov']}/{b['vec']}"
            as_ = f"{a['insns']}/{a['mem']}/{a['mov']}/{a['vec']}"
            rss = f"{rs['insns']}/{rs['mem']}/{rs['mov']}/{rs['vec']}"
            if same_profile:
                print(f"| {r['name']} | {bs} | {rss} | {fmt_ratio(b['insns'], rs['insns'])} | {b['loop_kind']} |")
            else:
                ds = (
                    f"{fmt_delta(a['insns'], b['insns'])}/"
                    f"{fmt_delta(a['mem'], b['mem'])}/"
                    f"{fmt_delta(a['mov'], b['mov'])}/"
                    f"{fmt_delta(a['vec'], b['vec'])}"
                )
                print(
                    f"| {r['name']} | {bs} | {as_} | {ds} | {rss} "
                    f"| {fmt_ratio(b['insns'], rs['insns'])} | {fmt_ratio(a['insns'], rs['insns'])} |"
                )
        return

    # Plain-text aligned table.
    print(f"Static hot-loop comparison (before={before_label}, after={after_label}, vs rustc -O)")
    print(
        f"{'kernel':22} {'before(i/m/mv/v)':>18} {'after(i/m/mv/v)':>18} "
        f"{'delta(i)':>9} {'rust(i/m/mv/v)':>18} {'bef/rs':>7} {'aft/rs':>7}"
    )
    print("-" * 105)
    for r in results:
        b = r["before"]
        a = r["after"]
        rs = r["rust"]
        bs = f"{b['insns']}/{b['mem']}/{b['mov']}/{b['vec']}"
        as_ = f"{a['insns']}/{a['mem']}/{a['mov']}/{a['vec']}"
        rss = f"{rs['insns']}/{rs['mem']}/{rs['mov']}/{rs['vec']}"
        di = fmt_delta(a["insns"], b["insns"])
        print(
            f"{r['name']:22} {bs:>18} {as_:>18} {di:>9} {rss:>18} "
            f"{fmt_ratio(b['insns'], rs['insns']):>7} {fmt_ratio(a['insns'], rs['insns']):>7}"
        )

    # Aggregate summary.
    tot_b = sum(r["before"]["insns"] for r in results)
    tot_a = sum(r["after"]["insns"] for r in results)
    tot_r = sum(r["rust"]["insns"] for r in results)
    changed = [r for r in results if r["before"]["insns"] != r["after"]["insns"] or r["before"]["vec"] != r["after"]["vec"]]
    print("-" * 105)
    print(
        f"TOTAL ({len(results)} kernels): before={tot_b} insns, after={tot_a} insns ({tot_a - tot_b:+d}), "
        f"rust={tot_r} insns | sum ratio before={fmt_ratio(tot_b, tot_r)}, after={fmt_ratio(tot_a, tot_r)}"
    )
    if not same_profile:
        print(f"Speed-switch diff ({before_label} -> {after_label}): {len(changed)}/{len(results)} kernels changed:")
        for r in changed:
            b, a = r["before"], r["after"]
            print(
                f"  {r['name']:22}: insns {b['insns']}->{a['insns']} ({a['insns']-b['insns']:+d}), "
                f"mem {b['mem']}->{a['mem']} ({a['mem']-b['mem']:+d}), "
                f"mov {b['mov']}->{a['mov']} ({a['mov']-b['mov']:+d}), "
                f"vec {b['vec']}->{a['vec']} ({a['vec']-b['vec']:+d})"
            )


def main():
    ap = argparse.ArgumentParser(description="Static hot-loop instruction comparison: Siqod vs Rust.")
    ap.add_argument("--kernels-dir", default=DEFAULT_KERNELS_DIR, help="Directory of paired .sq and .rs kernels.")
    ap.add_argument("--siq", default=None, help="Path to siq compiler executable.")
    ap.add_argument("--rustc", default=None, help="Path to rustc executable.")
    ap.add_argument("--before", default="default", help="Before speed-switch profile (default,vecx,tail,iv,flat,all).")
    ap.add_argument("--after", default="all", help="After speed-switch profile (default,vecx,tail,iv,flat,all).")
    ap.add_argument("--filter", default="", help="Substring filter for kernel names.")
    ap.add_argument("--md", action="store_true", help="Output Markdown table.")
    ap.add_argument("--json", default=None, help="Write detailed JSON report to file.")
    ap.add_argument("--dump-loop", default=None, help="Print detected hot-loop disassembly for matching kernel(s).")
    ap.add_argument("--sort-worst", action="store_true", help="Sort output by worst after/rust ratio descending.")
    args = ap.parse_args()

    siq_bin = find_siq(args.siq)
    rustc_bin = args.rustc or shutil.which("rustc")
    if not rustc_bin:
        print("error: rustc not found on PATH", file=sys.stderr)
        return 1

    use_wsl = shutil.which("objdump") is None
    if use_wsl and os.name != "nt":
        print("error: objdump not found on PATH", file=sys.stderr)
        return 1

    before_label, before_env, before_cli = parse_profile(args.before)
    after_label, after_env, after_cli = parse_profile(args.after)

    kdir = os.path.abspath(args.kernels_dir)
    names = sorted(
        f[:-3]
        for f in os.listdir(kdir)
        if f.endswith(".sq") and os.path.exists(os.path.join(kdir, f[:-3] + ".rs"))
    )
    if args.filter:
        names = [n for n in names if args.filter in n]
    if args.dump_loop:
        names = [n for n in names if args.dump_loop in n]
    if not names:
        print("error: no matching kernels found", file=sys.stderr)
        return 1

    work_dir = os.path.join(REPO, ".work", f"static_gap_{os.getpid()}")
    os.makedirs(work_dir, exist_ok=True)
    try:
        dis_pairs = []
        paths = {}
        for name in names:
            sq = os.path.join(kdir, name + ".sq")
            rs = os.path.join(kdir, name + ".rs")
            b_bin = os.path.join(work_dir, f"{name}_before.elf")
            a_bin = os.path.join(work_dir, f"{name}_after.elf")
            r_obj = os.path.join(work_dir, f"{name}_rust.obj")
            b_dis = b_bin + ".dis"
            a_dis = a_bin + ".dis"
            r_dis = r_obj + ".dis"

            build_siqod(siq_bin, sq, b_bin, before_env, before_cli)
            dis_pairs.append((b_bin, b_dis))
            if before_label == after_label:
                a_dis = b_dis
            else:
                build_siqod(siq_bin, sq, a_bin, after_env, after_cli)
                dis_pairs.append((a_bin, a_dis))
            build_rust(rustc_bin, rs, r_obj)
            dis_pairs.append((r_obj, r_dis))
            paths[name] = (b_dis, a_dis, r_dis)

        batch_disassemble(dis_pairs, work_dir, use_wsl)

        results = []
        for name in names:
            b_dis, a_dis, r_dis = paths[name]
            with open(b_dis, encoding="utf-8") as f:
                bf = parse_disassembly(f.read())
            bfn, bins = select_function(bf, "siqod")
            bm = analyze_hot_loop(bins, bfn)

            if a_dis == b_dis:
                am = bm
            else:
                with open(a_dis, encoding="utf-8") as f:
                    af = parse_disassembly(f.read())
                afn, ains = select_function(af, "siqod")
                am = analyze_hot_loop(ains, afn)

            with open(r_dis, encoding="utf-8") as f:
                rf = parse_disassembly(f.read())
            rfn, rins = select_function(rf, "rust")
            rm = analyze_hot_loop(rins, rfn)

            results.append({"name": name, "before": bm, "after": am, "rust": rm})

            if args.dump_loop:
                for tag, m in [(f"Siqod ({before_label})", bm), (f"Siqod ({after_label})", am), ("Rust (-O)", rm)]:
                    print(
                        f"\n=== {name} | {tag} | fn={m['func']} | kind={m['loop_kind']} "
                        f"| depth={m['loop_depth']} | insns={m['insns']} mem={m['mem']} "
                        f"mov={m['mov']} vec={m['vec']} ==="
                    )
                    for ins in m["loop_insns"]:
                        flags = []
                        if is_mem(ins):
                            flags.append("MEM")
                        if is_mov(ins):
                            flags.append("MOV")
                        if is_vec(ins):
                            flags.append("VEC")
                        ftag = f"  ; {','.join(flags)}" if flags else ""
                        print(f"  {ins['raw']}{ftag}")

        if args.sort_worst:
            results.sort(
                key=lambda r: (r["after"]["insns"] / r["rust"]["insns"]) if r["rust"]["insns"] else 0.0,
                reverse=True,
            )

        if not args.dump_loop:
            print_table(results, before_label, after_label, md=args.md)

        if args.json:
            serial = []
            for r in results:
                entry = {"name": r["name"]}
                for k in ("before", "after", "rust"):
                    m = dict(r[k])
                    m.pop("loop_insns", None)
                    entry[k] = m
                entry["ratio_before"] = (
                    round(r["before"]["insns"] / r["rust"]["insns"], 4) if r["rust"]["insns"] else None
                )
                entry["ratio_after"] = (
                    round(r["after"]["insns"] / r["rust"]["insns"], 4) if r["rust"]["insns"] else None
                )
                serial.append(entry)
            payload = {
                "before_profile": before_label,
                "after_profile": after_label,
                "kernels": serial,
            }
            with open(args.json, "w", encoding="utf-8", newline="\n") as f:
                json.dump(payload, f, indent=2)
    finally:
        shutil.rmtree(work_dir, ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
