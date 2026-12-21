#!/usr/bin/env python3
"""Run a product check for CI_PACKAGES (comma-separated names) or the workspace."""

import argparse
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Literal


def resolve(name: str, packages: dict[str, dict]) -> str:
    """Prefer exact package names, then unambiguous short names such as css or cli."""
    if name in packages:
        return name
    matches = [
        package for package, info in packages.items()
        if package.endswith(f"-{name}") or Path(info["manifest_path"]).parent.name == name
    ]
    if len(matches) != 1:
        reason = "ambiguous" if matches else "unknown"
        raise SystemExit(f"CI_PACKAGES: {reason} workspace package {name!r}")
    return matches[0]


def package_args(target: Literal["bdd", "bench"] | None = None) -> list[str]:
    """An empty list means a valid subset with no requested targets."""
    scope = os.environ.get("CI_PACKAGES", "").strip()
    if not scope:
        return ["--workspace"]

    try:
        data = subprocess.check_output(["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"])
    except subprocess.CalledProcessError as error:
        # Cargo already wrote the diagnostic to stderr.
        raise SystemExit(error.returncode) from error
    metadata = json.loads(data)
    members = set(metadata["workspace_members"])
    packages = {p["name"]: p for p in metadata["packages"] if p["id"] in members}
    selected = list(dict.fromkeys(resolve(name.strip(), packages) for name in scope.split(",")))
    if target:
        selected = [
            name for name in selected
            if any(matches_target(item, target) for item in packages[name]["targets"])
        ]
        if not selected:
            print(f"No {target} targets for CI_PACKAGES={scope}, skipping", file=sys.stderr)
    return [arg for name in selected for arg in ("-p", name)]


def matches_target(item: dict, target: str) -> bool:
    if target == "bdd":
        return "test" in item["kind"] and item["name"] == "bdd"
    return "bench" in item["kind"]


def run_bdd(args: list[str]) -> int:
    """Keep the BDD logs and status available even after a failing scenario."""
    output = Path("target/checks/bdd")
    output.mkdir(parents=True, exist_ok=True)
    with (output / "stdout.log").open("w+b") as stdout, (output / "stderr.log").open("w+b") as stderr:
        command = ["cargo", "test", *args, "--locked", "--all-features", "--test", "bdd"]
        result = subprocess.run(command, stdout=stdout, stderr=stderr)
        stdout.seek(0)
        stderr.seek(0)
        shutil.copyfileobj(stdout, sys.stdout.buffer)
        shutil.copyfileobj(stderr, sys.stderr.buffer)
    (output / "status").write_text(f"{result.returncode}\n", encoding="utf-8")
    return result.returncode


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("check", choices=("check-all-targets", "coverage", "hack", "test-default", "test-bdd"))
    check = parser.parse_args(argv).check
    if check == "coverage":
        return subprocess.run(["cargo", "llvm-cov", "nextest", *package_args(), "--all-features", "--locked"]).returncode
    if check == "hack":
        return subprocess.run(["cargo", "hack", "check", *package_args(), "--each-feature", "--locked"]).returncode
    if check == "test-bdd":
        args = package_args("bdd")
        return run_bdd(args) if args else 0
    if check == "check-all-targets":
        return subprocess.run(["cargo", "check", *package_args(), "--all-targets", "--locked"]).returncode
    # Compile platform-specific benches and examples in the same build as the
    # tests. The Nextest default filter leaves custom harnesses to their own tools.
    return subprocess.run(["cargo", "nextest", "run", *package_args(), "--all-targets", "--locked"]).returncode


if __name__ == "__main__":
    status = main()
    sys.exit(status if status >= 0 else 128 - status)
