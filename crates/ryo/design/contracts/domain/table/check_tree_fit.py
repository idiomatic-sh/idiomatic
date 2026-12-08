"""Run the real table through the project handover and the tree consumer contract."""

import argparse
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
WORKER_CASES = (
    "worker_translates_only_the_retained_cells", "handoff_errors",
    "requested_columns_are_a_set_and_numbering_follows_source_order",
    "a_source_publishes_each_block_before_polling_the_next",
)


def run_cases(command, cases):
    result = subprocess.run(command, cwd=RYO, capture_output=True, text=True)
    sys.stdout.write(result.stdout)
    sys.stderr.write(result.stderr)
    result.check_returncode()
    completed = set(result.stdout.splitlines())
    for case in cases:
        if f"test {case} ... ok" not in completed:
            raise ValueError(f"required consumer case did not run: {case}")


def check_source_fit(generated):
    """Compile the actual project handover and caller against the signed execute and operator interfaces."""
    project = generated / "idiomatic-sh-ryo-cross_file"
    source = (CONTRACTS / "application/project/tests/fit.rs").read_text()
    start = source.index("mod carry_contract {")
    end = source.index("\n}\n", start) + 2
    probe = project / "tests/source_contract.rs"
    probe.write_text("mod worker_transfer;\npub " + source[start:end]
                     + "\npub use carry_contract::two_blocks_from_one_source;\n")
    manifest = project / "Cargo.toml"
    with manifest.open("a") as file:
        file.write('\n[[test]]\nname = "source_contract"\npath = "tests/source_contract.rs"\n')
    subprocess.run(
        ["cargo", "rustc", "--offline", "--manifest-path", manifest, "--test", "source_contract",
         "--", "-Dwarnings"],
        cwd=RYO, check=True,
    )


def check_worker(promoted):
    dossier = CONTRACTS / "application/project"
    package = RYO / "crates/application/idiomatic-sh-ryo-cross_file"
    promoted = promoted or package.is_dir()
    if promoted:
        for name in ("interface.rs", "service.rs", "service_test.rs"):
            if not (package / "src/domain/carry" / name).is_file():
                raise ValueError(f"missing promoted carry source: {name}")
        for name in ("Cargo.toml", "Cargo.lock", "tests/worker_transfer.rs", "tests/worker_transfer_cases.rs",
                     "tests/worker_transfer_fixture.rs", "tests/streaming_transfer.rs"):
            if (dossier / name).exists():
                raise ValueError(f"staged carry copy must be retired: {name}")
        fit = dossier / "tests/fit.rs"
        if fit.is_file() and "mod worker_transfer;" in fit.read_text():
            raise ValueError("the project fit still imports the staged worker_transfer module")
        command = ["cargo", "test", "--offline", "--locked", "--manifest-path", package / "Cargo.toml", "--lib"]
    else:
        command = ["cargo", "test", "--offline", "--locked", "--manifest-path", dossier / "Cargo.toml", "--test", "worker_transfer"]
    listed = subprocess.check_output([*command, "--", "--list"], cwd=RYO, text=True)
    tests = [line.removesuffix(": test") for line in listed.splitlines() if line.endswith(": test")]
    for name in WORKER_CASES:
        found = [case for case in tests if case.split("::")[-1] == name
                 and (not promoted or case.startswith("domain::carry::service_test::"))]
        if len(found) != 1:
            raise ValueError(f"expected one {name} test, found {found}")
        run_cases([*command, "--", found[0], "--exact", "--test-threads=1"], found)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--promoted", action="store_true", help="check .14 carry source and tests in the built project")
    args = parser.parse_args()
    check_worker(args.promoted)
    with tempfile.TemporaryDirectory() as tmp:
        scratch = Path(tmp)
        generated = scratch / "fits"
        subprocess.run(
            [sys.executable, CONTRACTS / "checks/stub-workspace.py", CONTRACTS, generated],
            cwd=RYO, check=True,
        )
        if not args.promoted and not (RYO / "crates/application/idiomatic-sh-ryo-cross_file/Cargo.toml").is_file():
            check_source_fit(generated)
        tree = scratch / "tree-consumer"
        shutil.copytree(generated / "idiomatic-sh-ryo-tree", tree)
        manifest = tree / "Cargo.toml"
        text = manifest.read_text()
        original = tomllib.loads(text)["dependencies"]["idiomatic-sh-ryo-table"]["path"]
        text = text.replace(json.dumps(original), json.dumps(str(TABLE)))
        if Path(tomllib.loads(text)["dependencies"]["idiomatic-sh-ryo-table"]["path"]) != TABLE:
            raise ValueError("tree consumer did not bind the built table package")
        manifest.write_text(text)
        shutil.copy2(RYO / "tmp/Cargo.lock", tree / "Cargo.lock")
        run_cases(
            ["cargo", "test", "--offline", "--manifest-path", manifest, "--test", "fit",
             "--", CASE, "--exact"], [CASE],
        )


if __name__ == "__main__":
    main()
