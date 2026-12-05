"""Check the engine test and provider boundary on a disposable prepared workspace."""
import argparse
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("workspace", type=Path)
parser.add_argument("--tm", default="/workspaces/ryo-reference-images/2a207464c/tm")
args = parser.parse_args()
root = args.workspace.resolve() / "crates/ryo"
for package, expected in (("domain/idiomatic-sh-ryo-table", True), ("languages/idiomatic-sh-ryo-python", False)):
    tests = root / "crates" / package / "tests"
    tests.mkdir(exist_ok=True)
    with TemporaryDirectory(dir=tests) as case:
        file = Path(case) / "language_reference.rs"
        for source, want in [("// python\n", expected), ("// syntax tree\n", False)]:
            file.write_text(source)
            result = subprocess.run([args.tm, "check", "--format", "json", file.relative_to(root)], cwd=root, capture_output=True)
            if result.returncode not in (0, 1) or not result.stdout:
                raise SystemExit(result.stderr.decode())
            found = [f for f in json.loads(result.stdout)["findings"]
                     if f["rule"].split("#")[0] == "idiomatic.arch/no-language-names"
                     and f["path"].endswith(file.relative_to(root).as_posix())]
            if bool(found) != want:
                raise SystemExit(f"{file}: expected {want}, found {found}")
            print(package, source.strip(), len(found), flush=True)
