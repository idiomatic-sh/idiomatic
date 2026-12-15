"""Manifest contracts shared by measured replays and wrong-answer challenges."""

from dataclasses import dataclass, field


@dataclass(frozen=True)
class Contract:
    outputs: frozenset[str]
    receipts: dict[str, str]
    operations: int = 1
    points: dict[str, dict[str, str]] = field(default_factory=dict)
    outcomes: dict[tuple[str, str], str] = field(default_factory=dict)
    optional_dispatch: bool = False
    batch_clock: str | None = None


def recording_contract(capture, operation, outputs):
    """Mirror the runner's point inventory and statically identifiable dispatches."""
    receipts = {}
    calls = {}
    points = {}
    outcomes = {}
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
        if calls[name]:
            points[name] = {
                "calls": str(calls[name]),
                **{key: str(value) for key, value in counts.items()},
            }
        for key, value in point.get("outcomes", {}).items():
            outcomes[name, key] = f"count={value}"
        quantities.update((f"count.{key}", value) for key, value in counts.items())
        quantities.update(
            (f"outcome.{key}", value)
            for key, value in point.get("outcomes", {}).items()
        )
        for quantity, value in quantities.items():
            stage = f"point.{name}.{quantity}"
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
    count = capture["operations"][operation]
    batch = capture.get("batch_clocks", {}).get(operation)
    if batch is not None:
        if not component or entry is not None or count < 2 or calls != {batch: count}:
            raise ValueError(f"{operation}: invalid batch clock {batch}")
        receipts["component-batch-clock"] = "matched"
        receipts["component-dispatch-count"] = "matched"
    if component:
        if not any(calls.values()):
            raise ValueError(f"{operation}: component has no recorded calls")
        receipts["component-entry"] = "matched"
        if entry is not None or list(calls.values()) == [1]:
            if count != 1:
                raise ValueError(
                    f"{operation}: a single dispatch requires one operation"
                )
            receipts["component-dispatch-count"] = "matched"
        else:
            # Only Rust knows whether this multi-point run lent its enclosing clock.
            optional_dispatch = count == 1 and len(calls) > 1
    return Contract(
        frozenset(outputs), receipts, count, points, outcomes, optional_dispatch, batch
    )


def contract_for(path, capture, operation):
    names = capture.get("expected_outputs", {}).get(operation)
    if (
        not isinstance(names, list)
        or not names
        or any(not isinstance(n, str) or not n.strip() or "," in n for n in names)
        or len(names) != len(set(names))
    ):
        raise ValueError(f"{path}: invalid output names for {operation}")
    return recording_contract(capture, operation, names)


def verify_checks(contract, context, rows, *, audit=False):
    """Verify one complete positive control against its own manifest."""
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
        if stage in contract.receipts or stage in {"prepare", "run"}:
            continue
        if audit and stage == "audit.wrong-answer":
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
    return checks
