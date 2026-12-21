#!/usr/bin/env python3
"""Run Kani for the current product's workspace members with tests/kani/main.rs."""

import json
import os
import re
import subprocess
import sys
from pathlib import Path

VERIFIED = re.compile(r"^Complete - [1-9][0-9]* successfully verified harness(?:es)?\b", re.MULTILINE)


def packages(metadata: dict) -> list[str]:
    members = set(metadata["workspace_members"])
    selected = []
    for package in metadata["packages"]:
        if package["id"] not in members:
            continue
        source = Path(package["manifest_path"]).parent / "tests/kani/main.rs"
        if any(
            target["name"] == "kani" and "test" in target["kind"] and Path(target["src_path"]) == source
            for target in package["targets"]
        ):
            selected.append(package["name"])
    return selected


def main() -> int:
    metadata = subprocess.run(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], stdout=subprocess.PIPE, check=False,
    )
    if metadata.returncode:
        return metadata.returncode
    selected = packages(json.loads(metadata.stdout))
    if not selected:
        print("kani: no workspace test target at tests/kani/main.rs", file=sys.stderr)
        return 1
    status = 0
    # sccache does not preserve Kani's symbol tables and metadata.
    env = {**os.environ, "RUSTC_WRAPPER": "", "CARGO_BUILD_RUSTC_WRAPPER": ""}
    if home := os.environ.get("MODEL_CHECK_HOME"):
        env["KANI_HOME"] = os.path.expanduser(home)
    for package in selected:
        print(f"Checking Kani proofs in {package}", file=sys.stderr, flush=True)
        result = subprocess.run(
            ["cargo", "kani", "--locked", "--test", "kani", "-p", package],
            env=env,
            capture_output=True, text=True, check=False,
        )
        print(result.stdout, end="", flush=True)
        print(result.stderr, end="", file=sys.stderr, flush=True)
        if result.returncode:
            print(f"kani: {package} exited with {result.returncode}", file=sys.stderr)
            status = status or result.returncode
        elif not (VERIFIED.search(result.stdout) or VERIFIED.search(result.stderr)):
            print(f"kani: {package} verified no harnesses or reported no verification summary", file=sys.stderr)
            status = status or 1
    return status


if __name__ == "__main__":
    code = main()
    sys.exit(code if code >= 0 else 128 - code)
