"""Exercise source and dependency placements on a disposable projection of the landing manifests."""
import argparse
import json
from pathlib import Path
import subprocess
import tomllib
from tempfile import TemporaryDirectory

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("workspace", type=Path)
parser.add_argument("--tm", default="/workspaces/ryo-reference-images/2a207464c/tm")
args = parser.parse_args()
root = args.workspace.resolve() / "crates/ryo"

def evidence(path, rule, subject, expected):
    relative = path.relative_to(root)
    cmd = [args.tm, "check", "--format", "json", relative]
    result = subprocess.run(cmd, cwd=root, capture_output=True)
    if result.returncode not in (0, 1):
        raise SystemExit(result.stderr.decode())
    rows = [row for row in json.loads(result.stdout)["findings"]
            if row["rule"] == rule and row["path"].endswith(relative.as_posix()) and subject in row["message"]]
    print(relative, rule, len(rows), flush=True)
    if bool(rows) != expected:
        raise SystemExit("Placement did not give the expected result.")

manifest = root / "crates/domain/idiomatic-sh-ryo-table/Cargo.toml"
original = manifest.read_text()
try:
    dependency = 'probe = { package = "idiomatic-sh-ryo-profile", path = "../../outbound/idiomatic-sh-ryo-profile" }'
    manifest.write_text(original.replace("[dependencies]", "[dependencies]\n" + dependency))
    evidence(manifest, "idiomatic.arch/internal-package-allowlist", "idiomatic-sh-ryo-profile", True)
finally:
    manifest.write_text(original)
evidence(manifest, "idiomatic.arch/internal-package-allowlist", "idiomatic-sh-ryo-profile", False)

engine = root / "crates/application/idiomatic-sh-ryo-execute"
for directory, source, rule in [
    ("src/outbound", "use std::time::Instant;", "idiomatic.ryo/no-path-to"),
    ("tests", "use rayon::prelude::*;", "idiomatic.ryo/no-path-to"),
    ("benches", "fn own(cells: Vec<ryo_table::CellWord>) {}", "idiomatic.arch/no-cell-copies"),
    ("src/fixtures", "fn own(cells: Vec<ryo_table::CellWord>) {}", "idiomatic.arch/no-cell-copies"),
]:
    parent = engine / directory
    parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=parent) as temp:
        path = Path(temp) / "control.rs"
        path.write_text(source + "\n")
        evidence(path, rule, "", True)
        path.write_text("fn control() {}\n")
        evidence(path, rule, "", False)

rust = root / "crates/languages/idiomatic-sh-ryo-rust/src/outbound/job_scheduling/adapters/rayon/adapter.rs"
rust.parent.mkdir(parents=True, exist_ok=True)
previous = rust.read_bytes() if rust.exists() else None
try:
    rust.write_text("use rayon::prelude::*;\n")
    evidence(rust, "idiomatic.ryo/no-path-to", "", False)
    rust.write_text("use rayon::ThreadPoolBuilder;\n")
    evidence(rust, "idiomatic.ryo/no-path-to", "", True)
finally:
    if previous is None:
        rust.unlink()
    else:
        rust.write_bytes(previous)

# Isolate a declaration from forwarding and dependency feature activation.
try:
    sections = tomllib.loads(original)
    if "fixtures" in sections.get("features", {}):
        raise SystemExit("The control package already declares fixtures.")
    if "features" in sections:
        planted = original.replace("[features]", "[features]\nfixtures = []", 1)
    else:
        planted = original + "\n[features]\nfixtures = []\n"
    manifest.write_text(planted)
    evidence(manifest, "idiomatic.arch/no-fixtures-feature", "", True)
finally:
    manifest.write_text(original)
evidence(manifest, "idiomatic.arch/no-fixtures-feature", "", False)
