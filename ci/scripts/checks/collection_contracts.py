"""Verify typed contracts for all production items selected by Tastemaker."""

import os
import re
import subprocess
from argparse import ArgumentParser
from dataclasses import dataclass
from pathlib import Path

import tomllib

if __package__:
    from .component_replays import packages
    from .port_contracts import binaries
else:
    from component_replays import packages
    from port_contracts import binaries


@dataclass(frozen=True)
class Contract:
    """One member's test, instantiated checker and expected production module."""

    checker: str
    module: str


def placements(root, directories, specs):
    """Discover the denominator from production paths, independently of Rust tests."""
    owners = {directory / "src": directory for directory in directories}
    required = {}
    for spec in specs:
        if spec["spec"].split("@")[0] != "idiomatic.ryo/collection-contracts":
            continue
        checker = spec["params"]["checker"]
        entry = spec["params"]["entry"]
        if not re.fullmatch(r"crate(?:::\w+)+", checker) or not re.fullmatch(
            r"\w+", entry
        ):
            raise ValueError(f"invalid collection contract {spec}")
        for pattern in spec["include"]:
            collections = list(root.glob(pattern))
            if not collections:
                raise ValueError(f"unknown collection {pattern}")
            for collection in collections:
                source = next((p for p in collection.parents if p in owners), None)
                if source is None:
                    raise ValueError(
                        f"collection outside a Cargo library: {collection}"
                    )
                members = list(collection.glob("*/item.rs"))
                if not members:
                    raise ValueError(f"empty collection {collection}")
                tests = required.setdefault(owners[source], {})
                for path in members:
                    module = "::".join(path.parent.relative_to(source).parts)
                    test = f"{module}::item_test::{entry}"
                    if test in tests:
                        raise ValueError(f"duplicate contract for {test}")
                    tests[test] = Contract(
                        checker.removeprefix("crate::"), f"{module}::item"
                    )
    return required


def verify(library, expected, stdout, stderr):
    """Match the passing libtest owner to the checker's concrete Rust type."""
    passed = set(re.findall(r"(?m)^test (\S+) \.\.\. ok$", stdout))
    missing = set(expected)
    for line in stderr.splitlines():
        if not line.startswith("CONTRACT\t"):
            continue
        _, test, checker, subject = line.split("\t")
        if test not in missing or test not in passed:
            raise ValueError(f"expected one receipt from a passing member test: {test}")
        contract = expected[test]
        module, _, member = subject.rpartition("::")
        if (
            module != f"{library}::{contract.module}"
            or not re.fullmatch(r"\w+", member)
            or checker != f"{library}::{contract.checker}<{subject}>"
        ):
            raise ValueError(f"{test}: unexpected {checker} on {subject}")
        missing.remove(test)
    if missing:
        raise ValueError(
            f"{library}: missing compiled collection checks {sorted(missing)}"
        )


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--package", help="Only check this exact Cargo package")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[3] / "projects/ryo"
    specs = tomllib.loads((root / "tastemaker.toml").read_text())["specs"]
    crates = {directory: package for package, directory in packages(root, None)}
    selected = [
        (crates[directory], directory, expected)
        for directory, expected in placements(root, crates, specs).items()
        if args.package is None or crates[directory]["name"] == args.package
    ]
    if not selected:
        parser.error("no compiled collection contracts discovered")
    builds = {}
    for package_id, binary in binaries(root, selected):
        if package_id in builds:
            raise ValueError(f"multiple library test binaries for {package_id}")
        builds[package_id] = binary
    for package, directory, expected in selected:
        library, binary = builds[package["id"]]
        run = subprocess.run(
            [
                binary,
                "--exact",
                *sorted(expected),
                "--test-threads",
                "2",
                "--color",
                "never",
            ],
            cwd=directory,
            env=dict(os.environ, RYO_CONTRACT_RECEIPTS="1"),
            capture_output=True,
            text=True,
            check=False,
        )
        if run.returncode:
            print(run.stdout, run.stderr)
            run.check_returncode()
        verify(library, expected, run.stdout, run.stderr)
        print(f"{library}: verified {len(expected)} compiled collection contracts")


if __name__ == "__main__":
    main()
