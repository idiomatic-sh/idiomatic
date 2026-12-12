"""Challenge every declared workflow and component answer, once per capture.

Each capture must first match all declared outputs and recorded points. The runner
then challenges one reference value. At least one named comparison must reject
the edit, while unaffected comparisons may still match.
"""

import os
import re
import subprocess
import sys
from argparse import ArgumentParser
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

if __package__:
    from .component_replays import build_binary, manifests, packages
else:
    from component_replays import build_binary, manifests, packages


@dataclass(frozen=True)
class Contract:
    outputs: frozenset[str]
    receipts: dict[str, str]
    optional_dispatch: bool = False


def recording_contract(capture, operation, outputs):
    """Mirror the runner's point inventory and statically identifiable dispatches."""
    receipts = {}
    calls = {}
    for point in capture.get("points", []):
        if point["operation"] != operation:
            continue
        name = point["point"]
        if name in calls:
            raise ValueError(f"{operation}: duplicate point {name}")
        calls[name] = point["calls"]
        quantities = {"present": "true", "calls": calls[name]}
        counts = point.get("counts")
        if counts is None:
            counts = {key: point[key] for key in ("rows_in", "rows_out")}
        quantities.update((f"count.{key}", value) for key, value in counts.items())
        quantities.update(
            (f"outcome.{key}", value)
            for key, value in point.get("outcomes", {}).items()
        )
        for field, value in quantities.items():
            stage = f"point.{name}.{field}"
            if stage in receipts:
                raise ValueError(f"{operation}: ambiguous point check {stage}")
            receipts[stage] = f"expected={value} observed={value}"
    if not calls:
        receipts["points"] = "no points expected or observed"

    component = operation in capture.get("components", {})
    entry = capture.get("entry_clocks", {}).get(operation)
    if entry is not None:
        if not component or calls.get(entry) != 1:
            raise ValueError(f"{operation}: invalid enclosing clock {entry}")
        receipts["component-clock"] = "matched"
    optional_dispatch = False
    if component:
        if not any(calls.values()):
            raise ValueError(f"{operation}: component has no recorded calls")
        receipts["component-entry"] = "matched"
        count = capture["operations"][operation]
        if entry is not None or list(calls.values()) == [1]:
            if count != 1:
                raise ValueError(
                    f"{operation}: a single dispatch requires one operation"
                )
            receipts["component-dispatch-count"] = "matched"
        else:
            # Only Rust knows whether this multi-point run lent its enclosing clock.
            optional_dispatch = count == 1 and len(calls) > 1
    return Contract(frozenset(outputs), receipts, optional_dispatch)


def inventory(directory, selected=None):
    contracts = {}
    for path, digest, capture in manifests(directory):
        operations = capture.get("operations", {})
        for operation in operations:
            if selected is not None and operation != selected:
                continue
            identity = operation, digest
            if identity in contracts:
                raise ValueError(f"{path}: duplicate capture for {operation}")
            names = capture["expected_outputs"][operation]
            if (
                not isinstance(names, list)
                or not names
                or any(
                    not isinstance(n, str) or not n.strip() or "," in n for n in names
                )
                or len(names) != len(set(names))
            ):
                raise ValueError(f"{path}: invalid output names for {operation}")
            contracts[identity] = recording_contract(capture, operation, names)
    return contracts


def verify_sample(contract, context, rows):
    """Only a completed positive control may precede the challenge verdict."""
    checks = {}
    for status, stage, detail in rows:
        if status != "PASS":
            raise ValueError(f"{stage} {detail}")
        if stage in checks or not stage.strip():
            raise ValueError(f"duplicate or empty check {stage}")
        if not detail.startswith(context) or not detail[len(context) :].strip():
            raise ValueError(f"wrong context for {stage}")
        checks[stage] = detail[len(context) :]
    for stage in ("prepare", "run"):
        if checks.get(stage) != "completed":
            raise ValueError(f"incomplete {stage}")
    for stage, required in contract.receipts.items():
        if checks.get(stage) != required:
            raise ValueError(f"missing or incorrect {stage}")
    for stage, value in checks.items():
        if stage in contract.receipts or stage in {
            "prepare",
            "run",
            "audit.wrong-answer",
        }:
            continue
        if stage.startswith(("oracle.", "prepare.")):
            continue
        if (
            contract.optional_dispatch
            and stage == "component-dispatch-count"
            and value == "matched"
        ):
            continue
        raise ValueError(f"unexpected check {stage}")
    outputs = {
        stage.removeprefix("oracle."): value
        for stage, value in checks.items()
        if stage.startswith("oracle.")
    }
    if outputs.keys() != contract.outputs or set(outputs.values()) != {"matched"}:
        raise ValueError("incomplete named output checks")
    if rows[-1][1] != "audit.wrong-answer":
        raise ValueError("missing final wrong-answer verdict")
    prefix, sep, names = checks["audit.wrong-answer"].partition("=")
    rejected = names.split(",")
    if (
        prefix != "rejected"
        or not sep
        or len(set(rejected)) != len(rejected)
        or not set(rejected) <= contract.outputs
    ):
        raise ValueError("invalid rejected outputs")


def verify_report(contracts, stdout):
    """Group contiguous checks by the exact operation and raw capture digest."""
    lines = stdout.splitlines()
    errors = []
    seen = set()
    passed = failed = 0
    current = None
    rows = []

    def finish():
        if current is None:
            return
        operation, digest = current
        try:
            verify_sample(contracts[current], context, rows)
        except ValueError as error:
            errors.append(f"{operation}@{digest[:10]} {error}")

    for line in lines[:-1]:
        fields = line.split("\t")
        if (
            len(fields) != 5
            or fields[0] != "CHECK"
            or fields[1] not in {"PASS", "FAIL"}
        ):
            errors.append(f"unexpected output {line[:100]}")
            continue
        _, status, operation, stage, detail = fields
        passed += status == "PASS"
        failed += status == "FAIL"
        if stage == "capture":
            finish()
            current = None
            rows = []
            match = re.fullmatch(
                r"case (?:corpus=(\S+) )?digest=([0-9a-f]{64})", detail
            )
            if status != "PASS" or not match:
                errors.append(f"{operation} invalid capture {detail[:100]}")
                continue
            corpus, digest = match.groups()
            identity = operation, digest
            if identity not in contracts or identity in seen:
                errors.append(
                    f"{operation}@{digest[:10]} unexpected or duplicate capture"
                )
                continue
            seen.add(identity)
            current = identity
            context = (f"corpus={corpus} " if corpus else "") + "sample=1 "
        elif current is None or operation != current[0]:
            errors.append(f"{operation} orphan check {stage}")
        else:
            rows.append((status, stage, detail))
    finish()
    for operation, digest in sorted(contracts.keys() - seen):
        errors.append(f"{operation}@{digest[:10]} missing capture")
    if failed or lines[-1:] != [f"CHECK-SUMMARY\tpassed={passed}\tfailed=0"]:
        errors.append(f"inconsistent or failed summary ({failed} failed checks)")
    return errors


def audit(binary, directory, contracts, selected):
    command = [binary, "--audit", "--samples", "1"]
    if selected is not None:
        command.extend(["--case", selected])
    result = subprocess.run(
        command,
        cwd=directory,
        env=dict(os.environ, RYO_REPLAY_FORMAT="text"),
        capture_output=True,
        check=False,
        text=True,
    )
    errors = verify_report(contracts, result.stdout)
    if result.returncode:
        errors.append(f"exit {result.returncode} {result.stderr.strip()[:180]}")
    return errors


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--package", help="Select one exact Cargo package name")
    parser.add_argument("--case", help="Select one exact operation in that package")
    args = parser.parse_args()
    if args.case is not None and not args.package:
        parser.error("--case requires --package")
    root = Path(__file__).resolve().parents[3] / "projects/ryo"
    failures = Counter()
    total = 0
    for package, directory in packages(root, args.package):
        name = package["name"]
        try:
            contracts = inventory(directory, args.case)
            if not contracts:
                continue
            total += len(contracts)
            binary = build_binary(root, package)
            errors = audit(binary, directory, contracts, args.case)
        except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
            errors = [str(error)]
        if errors:
            failures[name] += len(errors)
            print(
                f"{name}: {len(errors)} issues | " + " | ".join(errors[:3]), flush=True
            )
        else:
            print(f"{name}: verified {len(contracts)} captures", flush=True)
    if failures:
        sys.exit(
            f"Replay audit failed in {len(failures)} packages ({failures.total()} issues)"
        )
    if not total:
        sys.exit("no matching replay captures")
    print(f"Verified {total} replay captures and wrong-answer controls.")


if __name__ == "__main__":
    main()
