"""Check runnable destinations in tests.tsv from the rebuilt crates/ryo workspace."""
import argparse
import json
import re
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
PACKAGE = "idiomatic-sh-ryo-relations"


def output(*args):
    return subprocess.check_output(args, text=True)


def registered(package, manifest):
    data = json.loads(output("cargo", "nextest", "list", "-p", package,
                             "--manifest-path", str(manifest), "--message-format", "json"))
    return {suite["binary-name"]: {name for name, case in suite["testcases"].items() if not case["ignored"]}
            for suite in data["rust-suites"].values()}


def check_transfers():
    moves = [line.split("\t", 5) for line in (HERE / "moves.tsv").read_text().splitlines()[2:]]
    tests = (HERE / "tests.tsv").read_text().splitlines()[2:]
    for module in ("indent_region", "mention"):
        source = f"/relations/collections/relations/{module}/item_test.rs"
        if sum(row[4] == "left-behind" and source in row[5] for row in moves) != 1:
            raise ValueError(f"missing transfer in the local moves ledger for {module}")
        if any(line.split("\t")[1].endswith(source) for line in tests):
            raise ValueError(f"transferred test still assigned to relations: {module}")


def check(root):
    root = root.resolve()
    manifest = root / "Cargo.toml"
    suites = registered(PACKAGE, manifest)
    library = suites["ryo_relations"]
    rows = (HERE / "tests.tsv").read_text().splitlines()[2:]
    for line in rows:
        _, source, label, dest, _, _ = line.split("\t", 5)
        path = root / dest.split(PACKAGE + "/", 1)[1]
        label = label.split(": ", 1)[-1]
        if label == "fails" and source.endswith("language/adapter_test.rs"):
            # Decision 6. The refusal is unreachable through the compiled, infallible Catalog.
            continue
        if label.startswith("the doctests"):
            tests = output("cargo", "test", "--manifest-path", str(manifest), "--doc", "-p", PACKAGE, "--", "--list")
            expected = {name: 1 for name in (
                "RowScope", "RelationNotes", "FactForm", "FilledKey", "NodeExtent", "RelationSize",
                "scope_of", "key_columns", "needs_notes", "effective_extent", "covers_own_tree_for",
            )}
            # Form carries the extent and size examples through the same public call.
            expected["fact_form"] = 3
            for name in ["FlowBlock", "FlowEdge", "FlowMember", "FlowStep", "LookupScope"]:
                expected[name] = 3
            for name, count in expected.items():
                found = re.findall(r"::" + name + r" \(line \d+\): test$", tests, re.M)
                if len(found) < count:
                    raise ValueError(f"{name}: expected {count} retained doctests, found {len(found)}")
            continue
        if label == "fail_relation_defined_by_a_language":
            case = path / (label + ".rs")
            if case.read_bytes() != (HERE / "seal_case.rs").read_bytes() or not suites.get("compile_fail"):
                raise ValueError(f"missing complete seal case or trybuild driver at {case}")
            driver = (root / "tests/compile_fail.rs").read_text()
            if not re.search(r'compile_fail\(\s*"tests/ui/fail_relation_defined_by_a_language.rs"\s*\)', driver):
                raise ValueError("trybuild driver must run this UI case")
            continue
        if label == "succeeds":
            label = ("catalog_fake_contract" if source.endswith("fake_test.rs")
                     else "the_catalog_lists_the_function_relation")
        # Historical labels include prose and punctuation; each migrated Rust case
        # has a separate native function instead of a shared CASES-table runner.
        label = re.sub(r"[^a-z0-9]+", "_", label.lower()).strip("_")
        text = path.read_text()
        if path.is_relative_to(root / "tests/suites"):
            subject, leaf = path.relative_to(root / "tests/suites").with_suffix("").parts
            binary = {"contract": "contracts", "allocations": "allocations"}[leaf]
            name = f"suites::{subject}::{leaf}::{label}"
            if name not in suites.get(binary, set()):
                raise ValueError(f"{path}: missing registered {binary}::{name}")
            continue
        if path.parent == root / "tests":
            if label not in suites.get(path.stem, set()):
                raise ValueError(f"{path}: missing registered {label}")
            continue
        prefix = "::".join(path.relative_to(root / "src").with_suffix("").parts) + "::"
        if prefix + label in library:
            continue
        case = r'\bname:\s*CaseName\(\s*"' + re.escape(label) + r'"\s*\)'
        if not (re.search(case, text) and prefix + "succeeds" in library
                and re.search(r'\brun\(\s*CASES\s*,\s*Word::Succeeds\b', text)):
            raise ValueError(f"{path}: missing runnable case {label}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("root", nargs="?", type=Path)
    action.add_argument("--transfers-only", action="store_true")
    args = parser.parse_args()
    if args.transfers_only:
        check_transfers()
    else:
        check(args.root)
