"""Report one Cargo package's line and region coverage as Asymptote BMF."""

import argparse
import json
import math
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory


def report(summary, benchmark):
    """Check each LLVM percentage before rounding it for BMF."""
    try:
        totals = summary["data"][0]["totals"]
        lines = totals["lines"]["percent"]
        regions = totals["regions"]["percent"]
    except (KeyError, IndexError, TypeError) as error:
        raise ValueError("expected line and region percentages in data[0].totals") from error

    metrics = {}
    for name, value in (("line-percent", lines), ("region-percent", regions)):
        if type(value) not in (int, float) or not 0 <= value <= 100 or not math.isfinite(value):
            raise ValueError(f"invalid {name}: {value!r}")
        metrics[name] = {"value": round(float(value), 2)}
    return {benchmark: metrics}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--package", required=True)
    parser.add_argument("--benchmark", required=True)
    args = parser.parse_args()
    try:
        with TemporaryDirectory() as directory:
            path = Path(directory) / "cov.json"
            subprocess.run(
                [
                    "cargo", "llvm-cov", "nextest", "-p", args.package, "--all-features",
                    "--locked", "--json", "--summary-only", "--output-path", str(path),
                ],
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
