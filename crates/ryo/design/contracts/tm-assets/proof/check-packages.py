"""Resolve both manifests and validate the release inventory selected for the isolated scenario run."""
import argparse
from pathlib import Path
import re
import shutil
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("workspace", type=Path)
parser.add_argument("snapshot", type=Path)
parser.add_argument("--tm", default="/workspaces/ryo-reference-images/2a207464c/tm")
args = parser.parse_args()
work = args.workspace.resolve()
snapshot = args.snapshot.resolve()
if snapshot.exists() or snapshot.is_relative_to(work):
    parser.error("snapshot must be a new directory outside the prepared workspace")
for root in (work, work / "crates/ryo"):
    subprocess.run([args.tm, "--root", root, "update"], check=True)
    lock = root.relative_to(work) / "tastemaker.lock"
    supplied = Path(__file__).resolve().parents[1] / lock
    if (work / lock).read_bytes() != supplied.read_bytes():
        raise SystemExit(f"Resolved {lock} differs from the landing lock")
command = [args.tm, "--root", work / "crates/ryo", "validate"]
result = subprocess.run(command, capture_output=True, text=True)
unused = set()
if result.returncode:
    first = result.stderr.splitlines()[0]
    if "no lock in the repository reads these versions" not in first:
        raise SystemExit(result.stderr)
    roots = {"idiomatic.arch": "tastemaker", "idiomatic.ryo": "crates/ryo/tastemaker",
             "idiomatic.benchmarks": "tastemaker/benchmarks"}
    for package, kind, name, version in re.findall(r'`([^/`]+)/(rule|spec|template)/([^@`]+)@([\d.]+)`', first):
        unused.add(work / roots[package] / (kind + "s") / name / version)
    print(first, flush=True)

def skip(directory, names):
    return [name for name in names if Path(directory) / name in unused
            or name == ".tastemaker_cache" or Path(directory) / name == work / "stubs"]

shutil.copytree(work, snapshot, ignore=skip)
for root in (snapshot, snapshot / "crates/ryo"):
    subprocess.run([args.tm, "--root", root, "validate"], check=True)
