"""Plant H3 and H4 violations in a fresh copy of a generated checklist workspace; exit zero if every rule fires."""
from pathlib import Path
import argparse
import json
import os
import re
import tomllib
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
TM = "/workspaces/idiomatic-target/ryo-redo-ts/landing-139/tm"


def append(path, code):
    with path.open("a") as dest:
        dest.write("\n" + code.rstrip() + "\n")


def require(text, marker):
    if marker not in text:
        raise SystemExit(f"Missing planted finding: {marker}")
    print(marker)


def main(original, copy):
    shutil.copytree(original, copy)
    table = copy / "idiomatic-sh-ryo-table/src"
    measure = copy / "idiomatic-sh-ryo-measure"
    table_manifest = table.parent / "Cargo.toml"
    features = table_manifest.read_text()
    section = tomllib.loads(features).get("features")
    additions = ['case-support = ["fixtures"]']
    if section is None or "fixtures" not in section:
        additions.append("fixtures = []")
    if section is None:
        append(table_manifest, "[features]\n" + "\n".join(additions))
    else:
        table_manifest.write_text(features.replace("[features]", "[features]\n" + "\n".join(additions), 1))
    parent = table / "tables.rs"
    fixture_module = re.compile(r'(?m)^(?:#\[cfg\([^\n]+\)\]\s*)?(?:pub\s+)?mod fixtures;')
    contents = parent.read_text()
    exposed = fixture_module.sub("pub mod fixtures;", contents)
    parent.write_text(exposed if fixture_module.search(contents) else contents + "\npub mod fixtures;\n")
    fixture = table / "tables/fixtures.rs"
    if not fixture.exists() or "pub mod contract;" not in fixture.read_text():
        append(fixture, "pub mod contract;")
    (table / "tables/fixtures").mkdir(exist_ok=True)
    append(table / "lib.rs", """pub trait ChecklistPort {}
pub struct ChecklistRemote;
impl ChecklistPort for ChecklistRemote {}
#[cfg(feature = "case-support")]
pub fn checklist_exported_helper() {}
pub struct ChecklistUnused;
pub struct ChecklistResult;
pub fn checklist_result() -> ChecklistResult { ChecklistResult }""")
    append(table / "tables/fixtures.rs", "pub struct ChecklistDouble;")
    append(table / "tables/fixtures/contract.rs", """pub fn checklist_case<T: crate::ChecklistPort>(_: &T) {}
pub fn checklist_make_double() -> super::ChecklistDouble { super::ChecklistDouble }""")
    append(measure / "Cargo.toml", """[dev-dependencies]
adapter = { package = "idiomatic-sh-ryo-table", path = "../idiomatic-sh-ryo-table", features = ["fixtures", "case-support"] }""")
    append(measure / "tests/fit.rs", """pub fn checklist_plant<T: adapter::ChecklistPort>(port: &T) {
    adapter::tables::fixtures::contract::checklist_case(port);
    let _ = adapter::tables::fixtures::ChecklistDouble;
    let _ = adapter::checklist_result();
}
fn checklist_needs_port<T: adapter::ChecklistPort>(_: T) {}
struct ChecklistLocal;
impl adapter::ChecklistPort for ChecklistLocal {}
pub fn checklist_providers() {
    checklist_needs_port(ChecklistLocal);
    checklist_needs_port(adapter::ChecklistRemote);
}""")
    result = subprocess.run([sys.executable, "-B", ROOT / "checks/checklist-workspace.py", "--workspace", copy],
                            stdout=subprocess.PIPE, text=True)
    if result.returncode != 1:
        raise SystemExit(f"Checklist returned {result.returncode}; expected findings")
    fixture_line = next(n for n, line in enumerate((table / "tables/fixtures.rs").read_text().splitlines(), 1)
                        if "pub struct ChecklistDouble;" in line)
    for marker in ("idiomatic-sh-ryo-measure/Cargo.toml:1: idiomatic.arch/internal-package-allowlist",
                   "idiomatic-sh-ryo-table/fixtures is declared as a test-only feature",
                   "idiomatic-sh-ryo-table/fixtures is enabled by a dependency",
                   f"tables/fixtures.rs:{fixture_line}: idiomatic.ryo/contract-fixture-surface",
                   "idiomatic-sh-ryo-table/case-support is enabled by a dependency",
                   "Exported test code idiomatic-sh-ryo-table/src/tables/fixtures/contract.rs:",
                   ":checklist_exported_helper",
                   "ryo_table::ChecklistRemote implementing ryo_table::ChecklistPort",
                   "Foreign test code idiomatic-sh-ryo-table/src/tables/fixtures/contract.rs:",
                   ":ChecklistUnused"):
        require(result.stdout, marker)
    for line in result.stdout.splitlines():
        if ("minimal-surface" in line and line.endswith((":ChecklistResult", ":checklist_result"))
                or "local-test-doubles" in line and "ChecklistLocal" in line):
            raise SystemExit(line)
    manifest = copy / "idiomatic-sh-ryo-tree/Cargo.toml"
    manifest.write_text("\n".join(line for line in manifest.read_text().splitlines()
                                 if not line.startswith("idiomatic-sh-ryo-measure =")) + "\n")
    run = subprocess.run([TM, "check", "--format", "json", manifest.relative_to(copy)], cwd=copy, text=True,
                         capture_output=True, env={**os.environ, "CARGO_NET_OFFLINE": "true"})
    if run.returncode != 1:
        raise SystemExit(run.stderr or run.stdout)
    require(str(json.loads(run.stdout)["findings"]), "IMPORTS requires dependency idiomatic-sh-ryo-measure")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("workspace", type=Path)
    parser.add_argument("copy", type=Path)
    args = parser.parse_args()
    main(args.workspace.resolve(strict=True), args.copy.resolve())
