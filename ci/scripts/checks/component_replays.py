"""Run every declared Ryo replay independently and verify component ownership."""

import json
import os
import re
import subprocess
import sys
from argparse import ArgumentParser
from collections import defaultdict
from dataclasses import dataclass
from hashlib import sha256
from pathlib import Path

import tomllib

if __package__:
    from .provider_key_replays import dispatched_key, fill_clock, verify_complete
    from .replay_evidence import Contract, contract_for, verify_checks
else:
    from provider_key_replays import dispatched_key, fill_clock, verify_complete
    from replay_evidence import Contract, contract_for, verify_checks


# Increment when the measured clock boundaries or the timing receipt format change.
TIMING_PROTOCOL = 1


def verify_report(
    operation, contracts, stdout, single_points=None, *, required_enclosures=()
):
    """Each measured component must enter the claimed production source."""
    _verify_samples(
        operation, contracts, stdout, single_points, required_enclosures, True
    )


def verify_workflow(operation, contracts, stdout):
    """A workflow without a component owner still owes a checked answer for every capture."""
    _verify_samples(operation, contracts, stdout, None, (), False)


def _verify_samples(
    operation, contracts, stdout, single_points, required_enclosures, component
):
    """Require a finished, successful suite and a measured answer for each capture."""
    lines = stdout.splitlines()
    passed = sum(line.startswith("CHECK\t") for line in lines)
    if lines[-1:] != [f"CHECK-SUMMARY\tpassed={passed}\tfailed=0"]:
        raise ValueError("missing or inconsistent final replay summary")
    rows = [line.split("\t") for line in lines[:-1]]
    remaining = dict(contracts)
    index = 0
    while index < len(rows):
        capture = rows[index]
        if len(capture) != 5 or capture[:4] != ["CHECK", "PASS", operation, "capture"]:
            raise ValueError(f"expected capture, got {capture}")
        match = re.fullmatch(
            r"case (?:corpus=(\S+) )?digest=([0-9a-f]{64})", capture[4]
        )
        if not match:
            raise ValueError(f"malformed capture identity: {capture[4]}")
        corpus, digest = match.groups()
        contract = remaining.pop(digest, None)
        if contract is None:
            raise ValueError(f"unexpected or duplicate capture {digest}")
        index += 1
        receipts = []
        while index < len(rows) and rows[index][0] == "CHECK":
            row = rows[index]
            if len(row) != 5 or row[:3] != ["CHECK", "PASS", operation]:
                raise ValueError(f"failed or malformed replay check: {row}")
            receipts.append((row[1], row[3], row[4]))
            index += 1
        context = (f"corpus={corpus} " if corpus else "") + "sample=1 "
        try:
            checks = verify_checks(contract, context, receipts)
            if component and checks.get("component-entry") != "matched":
                raise ValueError("missing component entry")
            if (
                digest in required_enclosures
                and checks.get("component-clock") != "matched"
            ):
                raise ValueError("missing enclosing span")
            if index >= len(rows) or rows[index] != [
                "OPERATIONS",
                operation,
                f"count={contract.operations}",
            ]:
                raise ValueError("missing or incorrect operation count")
            index += 1
            if index >= len(rows) or rows[index][:2] != ["REPLAY", operation]:
                raise ValueError("missing measurement")
            identity, clocks = _metrics(rows[index])
            expected = {"sample": "1", "capture": digest}
            if corpus:
                expected["corpus"] = corpus
            if identity != expected:
                raise ValueError("measured sample does not match the declared capture")
            index += 1
            index = _verify_points(
                rows, index, contract, clocks, (single_points or {}).get(digest)
            )
        except ValueError as error:
            raise ValueError(f"capture {digest}: {error}") from error
    if remaining or not contracts:
        raise ValueError(f"expected captures {sorted(remaining)}")


def _metrics(row):
    values = dict(item.split("=", 1) for item in row[2:])
    if len(values) != len(row) - 2:
        raise ValueError(f"duplicate measurement field in {row}")
    clocks = tuple(values.pop(key, "") for key in ("wall_ns", "thread_cpu_ns"))
    if any(not value.isascii() or not value.isdigit() for value in clocks):
        raise ValueError(f"invalid clocks in {row}")
    return values, clocks


def _verify_points(rows, index, contract, clocks, single):
    points = dict(contract.points)
    outcomes = dict(contract.outcomes)
    while index < len(rows) and rows[index][0] == "POINT":
        row = rows[index]
        values, elapsed = _metrics(row)
        if values != points.pop(row[1], None):
            raise ValueError(f"unexpected point measurement {row}")
        if contract.batch_clock == row[1] and elapsed != clocks:
            raise ValueError("did not time the production batch")
        if single == row[1] and (values["calls"] != "1" or elapsed != clocks):
            raise ValueError("did not time the production call")
        index += 1
    while index < len(rows) and rows[index][0] == "OUTCOME":
        row = rows[index]
        if len(row) != 4 or outcomes.pop((row[1], row[2]), None) != row[3]:
            raise ValueError(f"unexpected outcome {row}")
        index += 1
    if points or outcomes or (single and single not in contract.points):
        raise ValueError(f"incomplete point measurements {points} {outcomes}")
    return index


@dataclass(frozen=True)
class ComponentCapture:
    digest: str
    workload: str
    source: str
    single_point: str | None
    keyed: bool
    point_calls: tuple
    contract: Contract
    entry_clock: str | None = None
    stored_workload: str | None = None


def packages(root, selected):
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        cwd=root,
        text=True,
    )
    for package in json.loads(metadata)["packages"]:
        directory = Path(package["manifest_path"]).parent
        if directory.is_relative_to(root / "crates") and (
            selected is None or selected == package["name"]
        ):
            yield package, directory


def captures(directory, selected=None):
    """Only components have production ownership and a timing comparison."""
    components, _ = inventory(directory, selected)
    return components


def manifests(directory):
    """Read each declared fixture once, preserving the runner's raw manifest identity."""
    fixture_dir = directory / "tests/fixtures"
    for manifest in sorted(fixture_dir.rglob("case.toml")):
        raw = manifest.read_bytes()
        yield manifest, sha256(raw).hexdigest(), tomllib.loads(raw.decode())


def workload_files(manifest, files):
    """Keep logical artifact names distinct from byte-preserving storage names."""
    artifacts = []
    seen = set()
    for file in files:
        path = file["path"]
        # Only a declared literal may use a storage suffix. Native captures
        # (including dotted names) keep their complete filename.
        logical = file.get("literal_path", path)
        if "literal_path" in file and (
            not isinstance(logical, str)
            or not logical
            or logical.endswith(("/", ".capture"))
            or path != logical + ".capture"
        ):
            raise ValueError(f"{manifest}: invalid literal_path for {path}")
        if logical in seen:
            raise ValueError(f"{manifest}: ambiguous workload artifact {logical}")
        seen.add(logical)
        artifacts.append((logical, file["sha256"], sorted(file["roles"])))
    return sorted(artifacts)


def inventory(directory, selected=None):
    """Separate component captures from workflow answers in one pass over the manifests."""
    workflows = defaultdict(dict)
    seen = set()
    operations = defaultdict(dict)
    sources = {}
    fixture_dir = directory / "tests/fixtures"
    for manifest, digest, capture in manifests(directory):
        components = capture.get("components", {})
        for operation in capture.get("operations", {}):
            if selected and operation != selected:
                continue
            if (operation, digest) in seen:
                raise ValueError(f"{manifest}: duplicate capture for {operation}")
            seen.add((operation, digest))
            if operation not in components:
                workflows[operation][digest] = contract_for(
                    manifest, capture, operation
                )
        for operation, source in components.items():
            if selected and operation != selected:
                continue
            previous = sources.setdefault(operation, source)
            if previous != source:
                raise ValueError(
                    f"{manifest}: {operation} names both {previous} and {source}"
                )
            points = [
                p for p in capture.get("points", []) if p["operation"] == operation
            ]
            entry = capture.get("entry_clocks", {}).get(operation)
            fill = fill_clock(
                operation, capture["operations"][operation], points, entry
            )
            single = (
                fill
                or entry
                or (
                    points[0]["point"]
                    if len(points) == 1 and points[0]["calls"] == 1
                    else None
                )
            )
            # Compare captured input and answer bytes for this logical work. Descriptive
            # provenance and unrelated selectors do not affect what the replay executes.
            scoped = {
                "format": capture.get("format", 1),
                "operations": capture["operations"][operation],
                "files": workload_files(manifest, capture["files"]),
            }
            workload = sha256(
                json.dumps(scoped, sort_keys=True, default=str).encode()
            ).hexdigest()
            # Preserve comparisons against a parent that already used the
            # exact same stored paths and bytes before declaring literal_path.
            stored_workload = None
            if any("literal_path" in f for f in capture["files"]):
                scoped["files"] = sorted(
                    (f["path"], f["sha256"], sorted(f["roles"]))
                    for f in capture["files"]
                )
                stored_workload = sha256(
                    json.dumps(scoped, sort_keys=True, default=str).encode()
                ).hexdigest()
            operations[operation][manifest.relative_to(fixture_dir).as_posix()] = (
                ComponentCapture(
                    digest,
                    workload,
                    source,
                    single,
                    any(p["point"].endswith(".fill_key") for p in points),
                    tuple((p["point"], p["calls"]) for p in points if p["calls"] > 0),
                    contract_for(manifest, capture, operation),
                    entry,
                    stored_workload,
                )
            )
    mixed = sources.keys() & workflows.keys()
    if mixed:
        raise ValueError(
            f"{directory}: inconsistent component declarations for {sorted(mixed)}"
        )
    return operations, workflows


def build_binary(root, package, profile=(), environment=None):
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
        raise ValueError(f"{package['name']}: undeclared {kind} replay target {name!r}")
    compiled = subprocess.check_output(
        [
            "cargo",
            "build",
            *profile,
            "--locked",
            f"--{kind}",
            name,
            "--package",
            package["name"],
            "--message-format=json-render-diagnostics",
        ],
        cwd=root,
        env=environment,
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
    return binary


def run_case(binary, directory, operation, echo):
    """Each operation starts a fresh benchmark process."""
    result = subprocess.check_output(
        [binary, "--case", operation, "--samples", "1"],
        cwd=directory,
        env=dict(os.environ, RYO_REPLAY_FORMAT="text"),
        text=True,
    )
    if echo:
        print(result, end="", flush=True)
    return result


def checked_output(
    binary,
    directory,
    operation,
    fixtures,
    *,
    echo=False,
    checks=(verify_report, dispatched_key),
):
    result = run_case(binary, directory, operation, echo)
    verify, dispatch = checks
    enclosed = {f.digest for f in fixtures.values() if f.entry_clock}
    verify(
        operation,
        {f.digest: f.contract for f in fixtures.values()},
        result,
        {f.digest: f.single_point for f in fixtures.values() if f.single_point},
        **({"required_enclosures": enclosed} if enclosed else {}),
    )
    key = dispatch(result, required=any(f.keyed for f in fixtures.values()))
    return result, key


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
    failures = []
    checked = 0
    checked_workflows = 0
    for package, directory in packages(root, args.package):
        operations, workflows = inventory(directory, args.case)
        if not operations and not workflows:
            continue
        binary = build_binary(root, package)
        for operation, digests in workflows.items():
            try:
                result = run_case(binary, directory, operation, echo=True)
                verify_workflow(operation, digests, result)
                checked_workflows += 1
            except subprocess.CalledProcessError as error:
                print(error.output, end="", flush=True)
                failures.append(
                    f"{package['name']}/{operation} exited {error.returncode}"
                )
            except (ValueError, KeyError) as error:
                failures.append(f"{package['name']}/{operation}: {error}")
        keys_by_source = defaultdict(dict)
        for operation, fixtures in operations.items():
            try:
                _, key = checked_output(
                    binary, directory, operation, fixtures, echo=True
                )
                if key is not None:
                    source = next(iter(fixtures.values())).source
                    keys_by_source[source][operation] = key
            except subprocess.CalledProcessError as error:
                print(error.output, end="", flush=True)
                failures.append(
                    f"{package['name']}/{operation} exited {error.returncode}"
                )
                continue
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
    if not checked and not checked_workflows:
        sys.exit("no replays registered")
    print(f"Verified {checked_workflows} independently selected workflow operations.")
    print(f"Verified {checked} individually selected component operations.")


if __name__ == "__main__":
    main()
