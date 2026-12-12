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
    from .component_timings import base_revision
    from .port_contracts import binaries
else:
    from component_replays import packages
    from component_timings import base_revision
    from port_contracts import binaries


@dataclass(frozen=True)
class Contract:
    """One member's test, instantiated checker and expected production module."""

    checker: str
    module: str
    shape: str


def base_scope(root, revision):
    """Read the base manifest and track production files renamed since that commit."""
    commit = subprocess.check_output(
        ["git", "rev-parse", "--verify", "--end-of-options", f"{revision}^{{commit}}"],
        cwd=root,
        text=True,
    ).strip()
    manifest = subprocess.check_output(
        ["git", "show", f"{commit}:./tastemaker.toml"], cwd=root
    )
    previous = tomllib.loads(manifest.decode("utf-8"))["specs"]
    changes = subprocess.check_output(
        [
            "git",
            "diff",
            "--relative",
            "--name-status",
            "-z",
            "--find-renames",
            "--diff-filter=R",
            commit,
            "--",
        ],
        cwd=root,
    )
    fields = iter(os.fsdecode(changes).split("\0")[:-1])
    renamed = {}
    for _, old, new in zip(fields, fields, fields, strict=True):
        original = root / old
        if original.name in ("item.rs", "adapter.rs") and any(
            original.parent.parent.match(root / pattern)
            for spec in contract_specs(previous)
            for pattern in spec["include"]
        ):
            renamed[original] = root / new
    return previous, renamed


def contract_specs(specs):
    """Select both pinned and unversioned collection specifications."""
    for spec in specs:
        if spec["spec"].split("@")[0] == "idiomatic.ryo/collection-contracts":
            yield spec


def member_files(collection):
    """Use the same production roles for current coverage and the base scope."""
    for role in ("item", "adapter"):
        yield from collection.glob(f"*/{role}.rs")


def placements(root, directories, specs, previous=(), renamed=None):
    """Discover the denominator from production paths, independently of Rust tests."""
    owners = {directory / "src": directory for directory in directories}
    required = {}
    covered = set()
    for spec in contract_specs(specs):
        checker = spec["params"]["checker"]
        entry = spec["params"]["entry"]
        shape = spec["params"].get("shape")
        if (
            shape not in ("function", "method")
            or not re.fullmatch(r"crate(?:::\w+)+", checker)
            or (shape == "method" and checker.count("::") < 2)
            or not re.fullmatch(r"\w+", entry)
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
                members = list(member_files(collection))
                if not members:
                    raise ValueError(f"empty collection {collection}")
                tests = required.setdefault(owners[source], {})
                covered.update(members)
                for path in members:
                    module = "::".join(path.parent.relative_to(source).parts)
                    test = f"{module}::{path.stem}_test::{entry}"
                    if test in tests:
                        raise ValueError(f"duplicate contract for {test}")
                    tests[test] = Contract(
                        checker.removeprefix("crate::"), f"{module}::{path.stem}", shape
                    )
    # Apply the old patterns to the current sources. A deleted member owes no test.
    dropped = {
        path.relative_to(root)
        for spec in contract_specs(previous)
        for pattern in spec["include"]
        for collection in root.glob(pattern)
        for path in member_files(collection)
        if path not in covered
    }
    for original, destination in (renamed or {}).items():
        if destination not in covered:
            raise ValueError(
                f"uncovered moved contract: {original.relative_to(root)} -> {destination.relative_to(root)}"
            )
    if dropped:
        raise ValueError(
            f"removed collection contracts for {sorted(map(str, dropped))}"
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
        # A concrete member may carry a qualified kit type. Keep the full
        # subject when matching the checker, including its type argument.
        outer, separator, argument = subject.partition("<")
        module, _, member = outer.rpartition("::")
        if separator and not re.fullmatch(r"\w+(?:::\w+)+>", argument):
            raise ValueError(f"{test}: unexpected generic subject {subject}")
        if contract.shape == "method":
            owner, _, method = contract.checker.rpartition("::")
            instantiated = f"{library}::{owner}<{subject}>::{method}"
        else:
            instantiated = f"{library}::{contract.checker}<{subject}>"
        if (
            module != f"{library}::{contract.module}"
            or not re.fullmatch(r"\w+", member)
            or checker != instantiated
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
    parser.add_argument("--base", help="Git revision for detecting dropped collections")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[3] / "projects/ryo"
    specs = tomllib.loads((root / "tastemaker.toml").read_text())["specs"]
    previous, renamed = base_scope(root, args.base or base_revision())
    crates = {directory: package for package, directory in packages(root, None)}
    selected = [
        (crates[directory], directory, expected)
        for directory, expected in placements(
            root, crates, specs, previous, renamed
        ).items()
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
