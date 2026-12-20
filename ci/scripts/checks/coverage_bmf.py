"""Report one Cargo package's line and region coverage as Asymptote BMF."""

import argparse
import json
import math
import os
import re
import subprocess
import sys
from contextlib import contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory


def report(summary, benchmark):
    """Require instrumented lines and regions before rounding their percentages."""
    try:
        totals = summary["data"][0]["totals"]
        lines = totals["lines"]
        regions = totals["regions"]
        measurements = (
            ("line", lines["count"], lines["percent"]),
            ("region", regions["count"], regions["percent"]),
        )
    except (KeyError, IndexError, TypeError) as error:
        raise ValueError("expected line and region counts and percentages in data[0].totals") from error

    metrics = {}
    for unit, count, value in measurements:
        if type(count) is not int or count <= 0:
            raise ValueError(f"invalid {unit} count: {count!r}")
        name = f"{unit}-percent"
        if type(value) not in (int, float) or not 0 <= value <= 100 or not math.isfinite(value):
            raise ValueError(f"invalid {name}: {value!r}")
        metrics[name] = {"value": round(float(value), 2)}
    return {benchmark: metrics}


@contextmanager
def coverage_target(package):
    """Keep a warm package build, with a private fallback for overlapping runs of that package."""
    target = Path(os.environ.get("CARGO_TARGET_DIR", Path(__file__).resolve().parents[3] / "target"))
    root = Path(os.environ.get("CARGO_LLVM_COV_TARGET_DIR", target / "llvm-cov-target")).resolve()
    root.mkdir(parents=True, exist_ok=True)
    busy = root / f".{package}.busy"
    try:
        busy.mkdir()
    except FileExistsError:
        with TemporaryDirectory(dir=root, prefix=f"{package}-") as directory:
            yield Path(directory)
    else:
        try:
            yield root / package
        finally:
            busy.rmdir()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--package", required=True)
    parser.add_argument("--benchmark", required=True)
    args = parser.parse_args()
    if not re.fullmatch(r"[\w-]+", args.package):
        parser.error("expected a Cargo package name")
    try:
        with TemporaryDirectory() as directory, coverage_target(args.package) as target:
            path = Path(directory) / "cov.json"
            subprocess.run(
                [
                    "cargo", "llvm-cov", "nextest", "-p", args.package, "--all-features",
                    "--locked", "--json", "--summary-only", "--output-path", str(path),
                ],
                env={
                    **os.environ,
                    "CARGO_LLVM_COV_TARGET_DIR": str(target),
                    "CARGO_LLVM_COV_BUILD_DIR": str(target),
                },
                stdout=sys.stderr,
                stderr=sys.stderr,
                check=True,
            )
            result = report(json.loads(path.read_text(encoding="utf-8")), args.benchmark)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"{args.package}: {error}")
    print(json.dumps(result, allow_nan=False))


if __name__ == "__main__":
    main()
