#!/usr/bin/env python3
"""Compile Cargo's bench selection once and run its executables in parallel."""

import json
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

if __package__:
    from . import cargo_scope
else:
    import cargo_scope


def run_bench(target: tuple[str, Path]) -> int:
    executable, directory = target
    # Match Cargo's package working directory and inherit both output streams.
    print(f"Running {executable} --test", file=sys.stderr, flush=True)
    try:
        result = subprocess.run([executable, "--test"], cwd=directory)
    except OSError as error:
        print(f"Cannot launch {executable}: {error}", file=sys.stderr)
        return 127
    if result.returncode:
        print(f"{executable} exited with {result.returncode}", file=sys.stderr)
    return result.returncode


def main() -> int:
    args = cargo_scope.package_args("bench")
    if not args:
        return 0
    build = subprocess.run(
        ["cargo", "test", *args, "--locked", "--benches", "--no-run", "--message-format=json"],
        stdout=subprocess.PIPE,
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
        elif message["reason"] == "compiler-artifact" and message["executable"]:
            if message["profile"]["test"] or "bench" in message["target"]["kind"]:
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


if __name__ == "__main__":
    status = main()
    sys.exit(status if status >= 0 else 128 - status)
