"""Check every destination in tests.tsv against the project's actual Cargo harnesses."""

import csv
from pathlib import Path
import subprocess
import sys

PACKAGE = "idiomatic-sh-ryo-cross_file"
ROOT = Path(sys.argv[1]).resolve()
CRATE = ROOT / "crates/ryo/crates/application" / PACKAGE
MANIFEST = Path(__file__).with_name("tests.tsv")
listings = {}


def cases(target):
    if target not in listings:
        args = ["cargo", "test", "-p", PACKAGE, *target, "--all-features", "--", "--list"]
        output = subprocess.check_output(args, cwd=ROOT, text=True)
        listings[target] = {line.removesuffix(": test") for line in output.splitlines() if line.endswith(": test")}
    return listings[target]


def check(row):
    source, name, dest = row[1:4]
    if name == "listing: one answer type":
        return  # B2 separately runs listing-diff.py and must succeed.
    path = ROOT / dest
    local = path.relative_to(CRATE)
    module = "::".join(local.with_suffix("").parts[1:])
    if name.startswith("compile_fail doctest"):
        marker = f"// {source}:{name.split()[-1]}"
        lines = path.read_text().splitlines()
        hits = [i for i, line in enumerate(lines) if line.strip() == "/// " + marker]
        if len(hits) != 1 or lines[hits[0] + 1].strip() != "/// ```compile_fail":
            raise ValueError(f"{dest}: expected one marked compile_fail block for {marker}")
        line_no = hits[0] + 2
        suffix = f"(line {line_no})"
        if not any(str(local) in test and test.endswith(suffix) for test in cases(("--doc",))):
            raise ValueError(f"{dest}:{line_no}: missing rustdoc registration")
        return
    suites = {
        "project_tables_contract": "project_tables_contract(&population)",
        "cross_file_sink_contract": "cross_file_sink_contract(&mut handover.file(), packed)",
        "cross_file_contract": "contract::cross_file_contract(&service)",
    }
    if name in suites:
        wrapper = name + "_registered"
        compact = "".join(path.read_text().split())
        start = compact.find(f"fn{wrapper}()")
        body = compact[start:].split("fn", 2)[1] if start >= 0 else ""
        if "".join(suites[name].split()) not in body:
            raise ValueError(f"{dest}: missing invocation of {suites[name]}")
        name += "_registered"
    if name.startswith("Scenario: "):
        if [line.strip() for line in path.read_text().splitlines()].count(name) != 1:
            raise ValueError(f"{dest}: missing or duplicate {name}")
        module = module.removesuffix("::acceptance") + "::acceptance"
        name = {"Scenario: an empty rule set's project pass finds nothing": "empty_rule_set",
                "Scenario: a frontier row emitted by a file reaches the project pass": "frontier_row"}[name]
    target = ("--lib",)
    if local.parts[0] == "tests":
        target = ("--test", local.stem)
        qualified = name
    else:
        qualified = f"{module}::{name}"
    if qualified not in cases(target):
        raise ValueError(f"{dest}: missing {qualified} in {target}")


with MANIFEST.open() as manifest:
    rows = csv.reader(manifest, delimiter="\t")
    next(rows)
    next(rows)
    for position, row in enumerate(rows, 3):
        try:
            check(row)
        except (ValueError, IndexError) as error:
            raise SystemExit(f"tests.tsv:{position}: {error}") from error
