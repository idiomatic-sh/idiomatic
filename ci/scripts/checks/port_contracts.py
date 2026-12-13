"""Verify shared port contracts run on each outbound adapter and port fake."""

import json
import os
import re
import subprocess
from argparse import ArgumentParser
from pathlib import Path

if __package__:
    from .component_replays import packages
else:
    from component_replays import packages


def placements(directory):
    """Discover implementations independently of their tests. A fake has no adapter member."""
    outbound = directory / "src/outbound"
    return {
        (source.parents[2].name, source.parent.name)
        for source in outbound.glob("*/adapters/*/adapter.rs")
    } | {
        (source.parents[1].name, None) for source in outbound.glob("*/fixtures/fake.rs")
    }


def verify(library, expected, stdout, stderr):
    """Only accept evidence from the matching implementation's own passing test."""
    missing = set(expected)
    passed = set(re.findall(r"(?m)^test (\S+) \.\.\. ok$", stdout))
    for line in stderr.splitlines():
        if not line.startswith("CONTRACT\t"):
            continue
        _, test, checker, subject = line.split("\t")
        owner = re.fullmatch(
            r"outbound::(\w+)::(?:adapters::(\w+)::adapter_test|fixtures::fake::tests)::\w+",
            test,
        )
        if not owner:
            continue
        port, member = owner.groups()
        if test not in passed:
            raise ValueError(f"{test} did not report a passing test")
        base = f"{library}::outbound::{port}"
        if member is None:
            name = "".join(word.capitalize() for word in port.split("_"))
            concrete = f"{base}::fixtures::fake::{name}Fake"
        else:
            name = "".join(word.capitalize() for word in f"{port}_{member}".split("_"))
            concrete = f"{base}::adapters::{member}::adapter::{name}Adapter"
        if (
            checker != f"{base}::fixtures::contract"
            or subject.partition("<")[0] != concrete
        ):
            raise ValueError(f"{test}: unexpected {checker} on {subject}")
        missing.discard((port, member))
    if missing:
        paths = sorted(
            f"{port}/adapters/{member}" if member else f"{port}/fixtures/fake"
            for port, member in missing
        )
        raise ValueError(f"{library}: missing shared contract execution for {paths}")


def library_name(target):
    """Match the library target name Cargo passes to rustc and rustdoc."""
    if set(target["kind"]).isdisjoint({"lib", "rlib", "dylib", "staticlib", "cdylib"}):
        return None
    return target["name"].replace("-", "_")


def binaries(root, selected):
    """Build exactly the library test harnesses that own these implementations."""
    command = [
        "cargo",
        "test",
        "--locked",
        "--all-features",
        "--lib",
        "--no-run",
        "--message-format=json-render-diagnostics",
    ]
    for package, _, _ in selected:
        command.extend(["--package", package["name"]])
    built = subprocess.check_output(command, cwd=root, text=True)
    for line in built.splitlines():
        event = json.loads(line)
        if (
            event["reason"] == "compiler-artifact"
            and event["executable"]
            and event["profile"]["test"]
            and (library := library_name(event["target"]))
        ):
            yield event["package_id"], (library, event["executable"])


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--package", help="Only check this exact Cargo package")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[3] / "projects/ryo"
    selected = [
        (pkg, directory, expected)
        for pkg, directory in packages(root, args.package)
        if (expected := placements(directory))
    ]
    if not selected:
        parser.error("no outbound implementations discovered")
    builds = {}
    for package_id, binary in binaries(root, selected):
        if package_id in builds:
            raise ValueError(f"multiple library test binaries for {package_id}")
        builds[package_id] = binary
    for package, directory, expected in selected:
        library, binary = builds[package["id"]]
        completed = subprocess.run(
            [binary, "outbound::", "--test-threads", "2", "--color", "never"],
            cwd=directory,
            env=dict(os.environ, RYO_CONTRACT_RECEIPTS="1"),
            capture_output=True,
            text=True,
            check=False,
        )
        if completed.returncode:
            print(completed.stdout, completed.stderr)
            completed.check_returncode()
        verify(library, expected, completed.stdout, completed.stderr)
        print(f"{library}: verified {len(expected)} outbound implementation contracts")


if __name__ == "__main__":
    main()
