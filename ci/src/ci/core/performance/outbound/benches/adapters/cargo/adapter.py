"""Compile Cargo's bench selection once and run its executables in parallel."""

from __future__ import annotations

import json
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from ci.core.performance.domain.requests.types import Benches
from ci.kernel.packages.adapters.cargo.adapter import package_args
from ci.kernel.packages.types import PackagesResult

from ...errors import BenchesError
from ...interface import BenchesOutboundPort


def run_bench(target: tuple[str, Path]) -> int:
    executable, directory = target
    # Match Cargo's package working directory and inherit both output streams.
    print(f"Running {executable} --test", file=sys.stderr, flush=True)
    try:
        result = subprocess.run([executable, "--test"], check=False, cwd=directory)
    except OSError as error:
        print(f"Cannot launch {executable}: {error}", file=sys.stderr)
        return 127
    if result.returncode:
        print(f"{executable} exited with {result.returncode}", file=sys.stderr)
    return result.returncode


def execute(args: tuple[str, ...]) -> int:
    build = subprocess.run(
        ["cargo", "test", *args, "--locked", "--benches", "--no-run", "--message-format=json"],
        stdout=subprocess.PIPE,
        check=False,
    )
    targets = {}
    for line in build.stdout.splitlines(keepends=True):
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            sys.stdout.buffer.write(line)
            continue
        if message["reason"] == "compiler-message":
            diagnostic = message["message"]
            sys.stderr.write(diagnostic.get("rendered") or diagnostic["message"] + "\n")
        elif (
            message["reason"] == "compiler-artifact"
            and message["executable"]
            and (message["profile"]["test"] or "bench" in message["target"]["kind"])
        ):
            targets[message["executable"]] = Path(message["manifest_path"]).parent
    if build.returncode:
        return build.returncode
    if not targets:
        print("Cargo produced no bench executables", file=sys.stderr)
        return 1

    with ThreadPoolExecutor(max_workers=os.cpu_count() or 1) as pool:
        # Finish every target and report the first failure in Cargo's artifact order.
        codes = list(pool.map(run_bench, targets.items()))
    return next((code for code in codes if code), 0)


class CargoAdapter(BenchesOutboundPort):
    def run(self, request: Benches, packages: PackagesResult) -> int:
        try:
            return execute(tuple(package_args(packages)))
        except OSError as error:
            raise BenchesError("Could not run benches") from error
