#!/usr/bin/env python3
"""Run each fuzz/Cargo.toml binary from the product root, reusing fuzz/corpus/<target>."""

import argparse
import os
import subprocess
import sys
import tomllib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

if not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

from tools.install import nightly


def targets(manifest: dict) -> list[str]:
    names = [binary["name"] for binary in manifest.get("bin", [])]
    if not names or any(not isinstance(name, str) or not name or name.startswith("-") for name in names):
        raise ValueError("expected nonempty [[bin]] target names")
    if len(names) != len(set(names)):
        raise ValueError("expected distinct [[bin]] target names")
    return names


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--seconds", type=int, default=os.environ.get("FUZZ_SECONDS", "120"),
        help="seconds per target (default: FUZZ_SECONDS or 120)",
    )
    seconds = parser.parse_args(argv).seconds
    if seconds <= 0:
        parser.error("--seconds must be positive")
    manifest = Path("fuzz/Cargo.toml")
    try:
        names = targets(tomllib.loads(manifest.read_text(encoding="utf-8")))
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f"{manifest}: {error}", file=sys.stderr)
        return 1

    toolchain = f"+{nightly()}"

    def run(target: str) -> int:
        # cargo-fuzz owns the default corpus and artifact directories for each target.
        print(f"Fuzzing {target} for {seconds}s", file=sys.stderr, flush=True)
        command = ["cargo", toolchain, "fuzz", "run", target, "--", f"-max_total_time={seconds}"]
        result = subprocess.run(command, check=False)
        if result.returncode:
            print(f"fuzz: {target} exited with {result.returncode}", file=sys.stderr)
        return result.returncode

    with ThreadPoolExecutor(max_workers=os.cpu_count() or 1) as pool:
        codes = list(pool.map(run, names))
    status = next((code for code in codes if code), 0)
    for artifact in sorted(Path("fuzz/artifacts").rglob("*")):
        if artifact.name.startswith(("crash-", "oom-", "timeout-", "leak-")) and artifact.is_file():
            print(f"fuzz: crash artifact found at {artifact}", file=sys.stderr)
            status = status or 1
    return status


if __name__ == "__main__":
    code = main()
    sys.exit(code if code >= 0 else 128 - code)
