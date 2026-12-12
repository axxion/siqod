"""Assemble the kit for one external solver agent in a new folder (the maintainer runs this; nothing is sent anywhere).

    python eval/make_kit.py DEST [--siq PATH_TO_SIQ_SNAPSHOT] [--manifest FILE] [--tasks DIR]

DEST gets: eval/ (the harness only: no fixtures, no scorer, no PROTOCOL.md and no PREREGISTRATION.md, which state the hypotheses), eval-private/tasks/ (the task prompts and the hashed hidden vectors),
spec/core.md (the Siqod language doc of the Siqod condition), bin/siq(.exe) (the snapshot), and an empty FRICTION.md. It does NOT get the
authoring folder (references, plaintext expected outputs, sources): those stay in eval-private/author. The task set is checked against
the manifest first. A later run with a new task set passes its own manifest (copied into the kit as eval/manifest.json) and task folder;
the default is the manifest of this folder and eval-private/tasks."""
import argparse
import hashlib
import os
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import common  # noqa: E402

# the protocol and the pre-registration state the hypotheses and the analysis: the solver does not get them
KIT_EVAL = ["run.py", "common.py", "sandbox.py", "manifest.json"]


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("dest")
    ap.add_argument("--siq", default="", help="the compiler snapshot to copy (default: bin/siq.exe or bin/siq of the repository)")
    ap.add_argument("--manifest", default="", help="the manifest of the task set to pack (default: eval/manifest.json); it becomes eval/manifest.json of the kit")
    ap.add_argument("--tasks", default="", help="the folder of the task folders (default: EVAL_TASKS or eval-private/tasks)")
    a = ap.parse_args()
    if a.manifest:
        os.environ["EVAL_MANIFEST"] = os.path.abspath(a.manifest)
    if a.tasks:
        os.environ["EVAL_TASKS"] = os.path.abspath(a.tasks)
    dest = os.path.abspath(a.dest)
    repo = common.KIT
    if dest == repo or dest.startswith(repo + os.sep):
        raise SystemExit("the kit must go outside the repository")
    man = common.load_manifest()
    tasks = common.tasks_dir()
    h = common.taskset_hash(tasks, sorted(man["tasks"]))
    if h != man["taskset_sha256"]:
        raise SystemExit("the task set does not match the manifest")
    siq = a.siq or next((p for p in (os.path.join(repo, "bin", "siq.exe"), os.path.join(repo, "bin", "siq")) if os.path.exists(p)), "")
    if not siq or not os.path.exists(siq):
        raise SystemExit("no siq snapshot: pass --siq PATH")
    if os.path.exists(dest) and os.listdir(dest):
        raise SystemExit("the destination folder is not empty")
    os.makedirs(os.path.join(dest, "eval"))
    for n in KIT_EVAL:
        shutil.copyfile(common.manifest_path() if n == "manifest.json" else os.path.join(HERE, n), os.path.join(dest, "eval", n))
    shutil.copytree(tasks, os.path.join(dest, "eval-private", "tasks"))
    os.makedirs(os.path.join(dest, "spec"))
    shutil.copyfile(os.path.join(repo, "spec", "core.md"), os.path.join(dest, "spec", "core.md"))
    os.makedirs(os.path.join(dest, "bin"))
    shutil.copyfile(siq, os.path.join(dest, "bin", os.path.basename(siq) if os.path.basename(siq).startswith("siq") else "siq.exe"))
    with open(os.path.join(dest, "FRICTION.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write("# Friction notes\n\nOne entry per problem with the Siqod description or the compiler messages: what was unclear, which diagnostic misled, which std function could not be found. No task text, no hidden data.\n")
    for root, _, files in os.walk(dest):
        assert "author" not in root.split(os.sep), "the authoring folder must not be in a kit"
    print(f"kit written to {dest}")
    print(f"  task set sha256 {h}")
    print(f"  siq sha256 {hashlib.sha256(open(siq, 'rb').read()).hexdigest()}")
    print(f"  spec/core.md sha256 {common.sha256_bytes(common.file_lf_bytes(os.path.join(dest, 'spec', 'core.md')))}")


if __name__ == "__main__":
    main()
