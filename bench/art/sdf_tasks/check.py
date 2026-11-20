"""Grades one answer to one SDF object task (first-try measurement of `std.sdf`, docs/art-design.md section 5, A3).

    python check.py --task 04 --answer solution.sq [--siq PATH] [--std DIR] [--json]
    python check.py --self-test [--only 02,09] [--siq PATH] [--std DIR]

The answer is a Siqod file with `pub fn object() -> sdf.Sdf` (it may `use std.vec` and `std.sdf`; `std.math` and `std.noise`
are there as modules). The checker writes a package around it (`src/solution.sq` and a `main.sq` that evaluates the object
at the task's probe points and on the silhouette grids), builds it natively and runs it. Per task it reports:

  compiles       the answer built; if not, `message` is what the compiler said (the text a model sees for a second try)
  sign_agree     the share of the 200 probes where the answer is inside exactly when the reference is
  mae_ratio      the mean absolute error of the distance (both limited to +-quarter of the size) over the object's size
  iou            the intersection over union of the silhouettes from three directions (+x, +y, +z)
  pass           compiles, sign_agree >= 0.95, mae_ratio < 0.05 and every iou >= 0.80   (the thresholds are [measure]: see
                 THRESHOLDS; change them in one place)

stdout is a short message (`PASS` or what failed); `--json` prints the full result. Exit status 0 pass, 1 fail.
`--self-test` grades the answer key `refs/NN_*.sq` (every task must pass) and a wrong answer (a unit sphere: must fail).
Everything reads `tasks.json`, written by `make_tasks.py` from the Python mirror of the library; nothing here calls a model.
"""
import argparse, glob, json, os, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
THRESHOLDS = {"sign_agree": 0.95, "mae_ratio": 0.05, "iou": 0.80}
TIME_LIMIT = 120


def load_tasks():
    with open(os.path.join(HERE, "tasks.json"), encoding="utf-8") as f:
        return {t["id"]: t for t in json.load(f)}


def fl(x):
    return repr(float(x))


def main_source(t):
    probes = ",\n".join(f"        ({fl(p[0])}, {fl(p[1])}, {fl(p[2])})" for p in t["probes"])
    return f"""use std.io
use std.vec
use std.sdf
use pkg.solution

const GRID: Int = {t["grid"]}
const DEPTH: Int = {t["depth"]}

fn probes() -> List[(Float, Float, Float)] {{
    [
{probes}
    ]
}}

fn lo() -> List[Float] {{
    [{fl(t["lo"][0])}, {fl(t["lo"][1])}, {fl(t["lo"][2])}]
}}

fn hi() -> List[Float] {{
    [{fl(t["hi"][0])}, {fl(t["hi"][1])}, {fl(t["hi"][2])}]
}}

pub fn main() !io {{
    let s = solution.object()
    for p in probes() {{
        io.print("d {{s.dist(vec.Vec3.new(p.0, p.1, p.2))}}")
    }}
    let a = lo()
    let b = hi()
    let axes = [[1, 2], [0, 2], [0, 1]]
    for axis in 0..3 {{
        var row = ""
        for v in 0..GRID {{
            for u in 0..GRID {{
                var on = "0"
                for w in 0..DEPTH {{
                    var c = [0.0, 0.0, 0.0]
                    let iu = axes[axis][0]
                    let iv = axes[axis][1]
                    c[iu] = a[iu] + (b[iu] - a[iu]) * ((u.to[Float]() + 0.5) / GRID.to[Float]())
                    c[iv] = a[iv] + (b[iv] - a[iv]) * ((v.to[Float]() + 0.5) / GRID.to[Float]())
                    c[axis] = a[axis] + (b[axis] - a[axis]) * ((w.to[Float]() + 0.5) / DEPTH.to[Float]())
                    if s.dist(vec.Vec3.new(c[0], c[1], c[2])) < 0.0 {{
                        on = "1"
                        break
                    }}
                }}
                row = row + on
            }}
        }}
        io.print("s{{axis}} {{row}}")
    }}
}}
"""


def run(cmd, cwd, timeout=TIME_LIMIT):
    return subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, timeout=timeout, encoding="utf-8", errors="replace")


def siq_exe(arg):
    if arg:
        return arg
    if os.environ.get("SIQ"):
        return os.environ["SIQ"]
    root = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
    for cand in (os.path.join(root, "bin", "siq.exe"), os.path.join(root, "bin", "siq")):
        if os.path.exists(cand):
            return cand
    return "siq"


def grade(t, answer_path, siq, std=None):
    res = {"task": t["id"], "slug": t["slug"], "compiles": False, "message": "", "pass": False}
    work = tempfile.mkdtemp(prefix="sdftask-")
    try:
        os.makedirs(os.path.join(work, "src"))
        with open(os.path.join(work, "siq.toml"), "w", newline="\n") as f:
            f.write('[package]\nname = "sdf_task"\nversion = "0.1.0"\nedition = "2027"\n')
        shutil.copyfile(answer_path, os.path.join(work, "src", "solution.sq"))
        with open(os.path.join(work, "src", "main.sq"), "w", newline="\n") as f:
            f.write(main_source(t))
        exe = os.path.join(work, "task.exe" if os.name == "nt" else "task")
        cmd = [siq, "build", "src/main.sq", "-o", exe]
        if std:
            cmd[2:2] = ["--std", os.path.abspath(std)]
        b = run(cmd, work)
        if b.returncode != 0 or not os.path.exists(exe):
            res["message"] = (b.stderr or b.stdout).strip()[:4000]
            return res
        res["compiles"] = True
        r = run([exe], work)
        if r.returncode != 0:
            res["message"] = "run failed: " + (r.stderr or r.stdout).strip()[:2000]
            return res
        lines = r.stdout.replace("\r", "").split("\n")
        ds = [l[2:] for l in lines if l.startswith("d ")]
        sil = [l[3:] for l in lines if l[:2] in ("s0", "s1", "s2")]
        if len(ds) != len(t["probes"]) or len(sil) != 3:
            res["message"] = "unexpected output"
            return res
        size = t["size"]
        agree = 0
        err = 0.0
        cap = 0.25 * size
        for p, d in zip(t["probes"], ds):
            try:
                got = float(d)
            except ValueError:
                got = float("nan")
            ref = p[3]
            if got == got and (got < 0.0) == (ref < 0.0):
                agree += 1
            g = cap if got != got else max(-cap, min(cap, got))
            err += abs(g - max(-cap, min(cap, ref)))
        res["sign_agree"] = agree / len(ds)
        res["mae_ratio"] = err / len(ds) / size
        ious = []
        for k in range(3):
            a, b2 = sil[k], t["silhouettes"][k]
            inter = sum(1 for x, y in zip(a, b2) if x == "1" and y == "1")
            union = sum(1 for x, y in zip(a, b2) if x == "1" or y == "1")
            ious.append(1.0 if union == 0 else inter / union)
        res["iou"] = ious
        ok = (res["sign_agree"] >= THRESHOLDS["sign_agree"] and res["mae_ratio"] < THRESHOLDS["mae_ratio"]
              and min(ious) >= THRESHOLDS["iou"])
        res["pass"] = ok
        if not ok:
            res["message"] = "sign_agree %.2f mae_ratio %.3f iou %s" % (res["sign_agree"], res["mae_ratio"], " ".join("%.2f" % x for x in ious))
        return res
    finally:
        shutil.rmtree(work, ignore_errors=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--task")
    ap.add_argument("--answer")
    ap.add_argument("--siq")
    ap.add_argument("--std")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--only", help="with --self-test: task numbers, comma separated")
    a = ap.parse_args()
    tasks = load_tasks()
    siq = siq_exe(a.siq)
    if a.self_test:
        bad = 0
        wrong = os.path.join(tempfile.mkdtemp(prefix="sdfwrong-"), "wrong.sq")
        with open(wrong, "w", newline="\n") as f:
            f.write("use std.sdf\n\npub fn object() -> sdf.Sdf {\n    sdf.sphere(1.0)\n}\n")
        for path in sorted(glob.glob(os.path.join(HERE, "refs", "*.sq"))):
            tid = os.path.basename(path)[:2]
            if a.only and tid not in a.only.split(","):
                continue
            r = grade(tasks[tid], path, siq, a.std)
            w = grade(tasks[tid], wrong, siq, a.std)
            good = r["pass"] and not w["pass"]
            bad += 0 if good else 1
            print(tid, tasks[tid]["slug"], "key", "PASS" if r["pass"] else "FAIL " + r["message"], "| wrong sphere", "fails" if not w["pass"] else "PASSES (bad)",
                  "| agree %.2f mae %.3f" % (r.get("sign_agree", 0), r.get("mae_ratio", 1)))
        shutil.rmtree(os.path.dirname(wrong), ignore_errors=True)
        print("self-test:", "ok" if bad == 0 else f"{bad} task(s) wrong")
        sys.exit(1 if bad else 0)
    if not a.task or not a.answer:
        ap.error("--task and --answer (or --self-test)")
    res = grade(tasks[a.task], a.answer, siq, a.std)
    if a.json:
        print(json.dumps(res, indent=1))
    else:
        print("PASS" if res["pass"] else ("FAIL: " + res["message"] if res["message"] else "FAIL"))
    sys.exit(0 if res["pass"] else 1)


if __name__ == "__main__":
    main()
