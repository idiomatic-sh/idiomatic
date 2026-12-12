"""Verify each spec-backed Ryo component operation in an independent bench process."""

from collections import Counter, defaultdict
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
import tomllib


def main() -> None:
    root = Path(__file__).resolve().parents[3] / "projects/ryo"
    environment = dict(os.environ, RYO_REPLAY_FORMAT="text")
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        cwd=root,
        text=True,
    )
    checked = 0
    for package in json.loads(metadata)["packages"]:
        directory = Path(package["manifest_path"]).parent
        if not directory.is_relative_to(root / "crates"):
            continue
        operations = defaultdict(Counter)
        sources = {}
        for manifest in sorted((directory / "tests/fixtures").rglob("case.toml")):
            raw = manifest.read_bytes()
            capture = tomllib.loads(raw.decode())
            for operation, source in capture.get("components", {}).items():
                previous = sources.setdefault(operation, source)
                if previous != source:
                    raise ValueError(f"{manifest}: {operation} names both {previous} and {source}")
                operations[operation][sha256(raw).hexdigest()] += 1
        if not operations:
            continue
        compiled = subprocess.check_output(
            [
                "cargo", "build", "--locked", "--bench", "performance", "--package",
                package["name"], "--message-format=json-render-diagnostics",
            ],
            cwd=root,
            text=True,
        )
        binaries = [
            artifact["executable"]
            for line in compiled.splitlines()
            if (artifact := json.loads(line)).get("reason") == "compiler-artifact"
            and artifact["target"]["name"] == "performance"
            and artifact["package_id"] == package["id"]
            and artifact["executable"]
        ]
        binary, = binaries
        for operation, expected in operations.items():
            # Cargo sets this working directory when it runs a bench itself.
            result = subprocess.run(
                [binary, "--case", operation, "--samples", "1"],
                cwd=directory,
                text=True,
                stdout=subprocess.PIPE,
                env=environment,
            )
            print(result.stdout, end="", flush=True)
            result.check_returncode()
            digests = Counter()
            entries = 0
            for line in result.stdout.splitlines():
                fields = line.split("\t")
                if len(fields) != 5 or fields[:3] != ["CHECK", "PASS", operation]:
                    continue
                if fields[3] == "capture":
                    digests[fields[4].split("digest=")[-1]] += 1
                elif fields[3] == "component-entry":
                    entries += 1
            if digests != expected or entries != expected.total():
                raise ValueError(
                    f"{package['name']}/{operation}: expected {expected}, got {digests} "
                    f"and {entries} verified component entries"
                )
            checked += 1
    if not checked:
        sys.exit("no component replays registered")
    print(f"Verified {checked} individually selected component operations.")


if __name__ == "__main__":
    main()
