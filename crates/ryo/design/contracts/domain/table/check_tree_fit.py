"""Execute the tree consumer's lazy index fit against the real table and instrumentation."""

import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib


CONTRACTS = Path(__file__).resolve().parents[2]
RYO = CONTRACTS.parents[1]
TABLE = RYO / "crates/domain/idiomatic-sh-ryo-table"
CASE = "lazy_tree_index_reports_its_actual_table_counters"


def main():
    with tempfile.TemporaryDirectory() as tmp:
        scratch = Path(tmp)
        generated = scratch / "fits"
        subprocess.run(
            [sys.executable, CONTRACTS / "checks/stub-workspace.py", CONTRACTS, generated],
            cwd=RYO, check=True,
        )
        tree = scratch / "tree-consumer"
        shutil.copytree(generated / "idiomatic-sh-ryo-tree", tree)
        manifest = tree / "Cargo.toml"
        text = manifest.read_text()
        original = tomllib.loads(text)["dependencies"]["idiomatic-sh-ryo-table"]["path"]
        text = text.replace(json.dumps(original), json.dumps(str(TABLE)))
        if Path(tomllib.loads(text)["dependencies"]["idiomatic-sh-ryo-table"]["path"]) != TABLE:
            raise ValueError("tree consumer did not bind the built table package")
        manifest.write_text(text)
        shutil.copy2(RYO / "joined/Cargo.lock", tree / "Cargo.lock")
        result = subprocess.run(
            ["cargo", "test", "--offline", "--manifest-path", manifest, "--test", "fit",
             "--", CASE, "--exact"],
            cwd=RYO, capture_output=True, text=True,
        )
        sys.stdout.write(result.stdout)
        sys.stderr.write(result.stderr)
        result.check_returncode()
        if f"test {CASE} ... ok" not in result.stdout or "1 passed; 0 failed" not in result.stdout:
            raise ValueError("the real table consumer proof did not execute")


if __name__ == "__main__":
    main()
