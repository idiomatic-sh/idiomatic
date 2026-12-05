"""Check the CLI profile's reported samples against stacks in the launched product process."""

import json
from pathlib import Path
import re
import sys


def check(directory):
    profile = json.loads((directory / "by-crate.json").read_bytes())
    if (profile["target"], profile["workload"]) != ("image:ryo", "query-run"):
        raise ValueError("expected the nonempty ryo query-run workload")
    pid = int((directory / "product.pid").read_text())
    row = profile["kinds"]["P6-samples"]["ryo_cli"]
    symbols = json.loads((directory / "frame-map.json").read_bytes())["ryo_cli"]
    if pid <= 0 or type(row["value"]) is not int or row["value"] <= 0 or not symbols or not all(symbols):
        raise ValueError("expected a product PID, a positive sample count and decoded CLI frames")
    artifact = (directory / row["artifact"]).resolve()
    artifact.relative_to(directory.resolve())
    header = re.compile(rf"^\s*\S+\s+{pid}/\d+\s")
    samples = 0
    for record in re.split(r"\n\s*\n", artifact.read_text().strip()):
        first, _, stack = record.partition("\n")
        if header.match(first) and any(symbol in stack for symbol in symbols):
            samples += 1
    if samples != row["value"]:
        raise ValueError(f"product stacks contain {samples} CLI samples, profile reports {row['value']}")
    print(f"ryo_cli product samples {samples}")


if __name__ == "__main__":
    check(Path(sys.argv[1]))
