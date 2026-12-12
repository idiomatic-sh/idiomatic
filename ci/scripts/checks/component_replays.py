"""Verify each spec-backed Ryo component operation in an independent bench process."""

import json
import os
import re
import subprocess
import sys
from argparse import ArgumentParser
from collections import Counter, defaultdict
from hashlib import sha256
from pathlib import Path

import tomllib

if __package__:
    from .provider_key_replays import dispatched_key, verify_complete
else:
    from provider_key_replays import dispatched_key, verify_complete


def verify_report(operation, expected, stdout, single_points=None):
    """Require a finished, successful suite and a measured answer for each capture."""
    lines = stdout.splitlines()
    checks = [line.split("\t") for line in lines if line.startswith("CHECK\t")]
    for fields in checks:
        if len(fields) != 5 or fields[1] != "PASS":
            raise ValueError(f"failed or malformed replay check: {fields}")
    summaries = [line for line in lines if line.startswith("CHECK-SUMMARY\t")]
    if (
        summaries != [f"CHECK-SUMMARY\tpassed={len(checks)}\tfailed=0"]
        or lines[-1:] != summaries
    ):
        raise ValueError("missing or inconsistent final replay summary")

    measured = Counter()
    digest = None
    for index, line in enumerate(lines):
        fields = line.split("\t")
        if fields[:3] == ["CHECK", "PASS", operation]:
            stage, detail = fields[3:]
            if stage == "capture":
                if digest is not None:
                    raise ValueError(f"capture {digest} has no completed sample")
                match = re.fullmatch(
                    r"case (?:corpus=(\S+) )?digest=([0-9a-f]{64})", detail
                )
                if not match:
                    raise ValueError(f"malformed capture identity: {detail}")
                corpus, digest = match.groups()
                context = f"corpus={corpus} sample=1" if corpus else "sample=1"
                passed = set()
            elif digest is not None and detail == f"{context} matched":
                passed.add(stage)
        if fields[:2] == ["REPLAY", operation]:
            metrics = dict(field.split("=", 1) for field in fields[2:])
            if (
                digest is None
                or metrics.get("capture") != digest
                or metrics.get("sample") != "1"
                or metrics.get("corpus") != corpus
            ):
                raise ValueError("measured sample does not match the declared capture")
            if "component-entry" not in passed or not any(
                stage.startswith("oracle.") for stage in passed
            ):
                raise ValueError(
                    f"capture {digest} lacks a verified component entry or answer"
                )
            if single_points and digest in single_points:
                point = single_points[digest]
                detail = lines[index + 1].split("\t")
                if detail[:2] != ["POINT", point]:
                    raise ValueError(f"capture {digest} lacks its timed point {point}")
                timing = dict(field.split("=", 1) for field in detail[2:])
                if timing.get("calls") != "1" or any(
                    not timing.get(clock, "").isdigit()
                    or timing[clock] != metrics.get(clock)
                    for clock in ("wall_ns", "thread_cpu_ns")
                ):
                    raise ValueError(
                        f"capture {digest} did not time the production call"
                    )
            measured[digest] += 1
            digest = None
    if digest is not None or measured != expected:
        raise ValueError(f"expected {expected}, verified {measured}")


def main() -> None:
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--package", help="Select one exact Cargo package name")
    parser.add_argument(
        "--case", help="Select one exact captured operation in that package"
    )
    args = parser.parse_args()
    if args.case and not args.package:
        parser.error("--case requires --package")
    root = Path(__file__).resolve().parents[3] / "projects/ryo"
    environment = dict(os.environ, RYO_REPLAY_FORMAT="text")
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        cwd=root,
        text=True,
    )
    failures = []
    checked = 0
    for package in json.loads(metadata)["packages"]:
        if args.package and package["name"] != args.package:
            continue
        directory = Path(package["manifest_path"]).parent
        if not directory.is_relative_to(root / "crates"):
            continue
        operations = defaultdict(Counter)
        sources = {}
        single_points = defaultdict(dict)
        keyed_operations = set()
        for manifest in sorted((directory / "tests/fixtures").rglob("case.toml")):
            raw = manifest.read_bytes()
            capture = tomllib.loads(raw.decode())
            for operation, source in capture.get("components", {}).items():
                if args.case and operation != args.case:
                    continue
                previous = sources.setdefault(operation, source)
                if previous != source:
                    raise ValueError(
                        f"{manifest}: {operation} names both {previous} and {source}"
                    )
                digest = sha256(raw).hexdigest()
                operations[operation][digest] += 1
                points = [
                    p for p in capture.get("points", []) if p["operation"] == operation
                ]
                if any(point["point"].endswith(".fill_key") for point in points):
                    keyed_operations.add(operation)
                if len(points) == 1 and points[0]["calls"] == 1:
                    single_points[operation][digest] = points[0]["point"]
        if not operations:
            continue
        package_metadata = package["metadata"] or {}
        target = (
            package_metadata.get("ryo", {})
            .get("performance", {})
            .get("component-replay", {"kind": "bench", "name": "performance"})
        )
        kind, name = target["kind"], target["name"]
        if kind not in {"bench", "test"} or not any(
            declared["name"] == name and kind in declared["kind"]
            for declared in package["targets"]
        ):
            raise ValueError(
                f"{package['name']}: undeclared {kind} replay target {name!r}"
            )
        compiled = subprocess.check_output(
            [
                "cargo",
                "build",
                "--locked",
                f"--{kind}",
                name,
                "--package",
                package["name"],
                "--message-format=json-render-diagnostics",
            ],
            cwd=root,
            text=True,
        )
        binaries = [
            artifact["executable"]
            for line in compiled.splitlines()
            if (artifact := json.loads(line)).get("reason") == "compiler-artifact"
            and artifact["target"]["name"] == name
            and kind in artifact["target"]["kind"]
            and artifact["package_id"] == package["id"]
            and artifact["executable"]
        ]
        (binary,) = binaries
        keys_by_source = defaultdict(dict)
        for operation, expected in operations.items():
            # Cargo sets this working directory when it runs a bench itself.
            result = subprocess.run(
                [binary, "--case", operation, "--samples", "1"],
                cwd=directory,
                text=True,
                stdout=subprocess.PIPE,
                env=environment,
                check=False,
            )
            print(result.stdout, end="", flush=True)
            if result.returncode:
                failures.append(
                    f"{package['name']}/{operation} exited {result.returncode}"
                )
                continue
            try:
                verify_report(
                    operation, expected, result.stdout, single_points[operation]
                )
                key = dispatched_key(
                    result.stdout, required=operation in keyed_operations
                )
                if key is not None:
                    keys_by_source[sources[operation]][operation] = key
            except (ValueError, KeyError) as error:
                failures.append(f"{package['name']}/{operation}: {error}")
                continue
            checked += 1
        if not args.case:
            for source, keyed in keys_by_source.items():
                try:
                    verify_complete(source, keyed)
                except ValueError as error:
                    failures.append(f"{package['name']}/{error}")
    if failures:
        sys.exit("\n".join(failures))
    if not checked:
        sys.exit("no component replays registered")
    print(f"Verified {checked} individually selected component operations.")


if __name__ == "__main__":
    main()
