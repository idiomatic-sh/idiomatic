"""Adversarial transcripts for the all-capture replay audit."""

from hashlib import sha256
from pathlib import Path
from subprocess import CompletedProcess

import pytest

from ci.scripts.checks import replay_audit as gate
from ci.scripts.checks.replay_evidence import Contract, recording_contract

DIGEST = "a" * 64
OTHER = "b" * 64
OUTPUTS = frozenset({"rows", "count"})
COMPONENT = Contract(
    OUTPUTS,
    {
        "point.read-clock.present": "expected=true observed=true",
        "point.read-clock.calls": "expected=1 observed=1",
        "point.read-clock.count.rows": "expected=3 observed=3",
        "point.read-clock.outcome.skipped": "expected=0 observed=0",
        "component-entry": "matched",
        "component-clock": "matched",
        "component-dispatch-count": "matched",
    },
    points={"read-clock": {"calls": "1", "rows": "3"}},
    outcomes={("read-clock", "skipped"): "count=0"},
)
WORKFLOW = Contract(OUTPUTS, {"points": "no points expected or observed"})
ONE = {("read", DIGEST): COMPONENT}


def sample(operation="read", digest=DIGEST, corpus="ruff", *, component=True):
    prefix = f"CHECK\tPASS\t{operation}\t"
    context = f"corpus={corpus} " if corpus else ""
    rows = [prefix + f"capture\tcase {context}digest={digest}"]

    def check(name, result):
        rows.append(prefix + f"{name}\t{context}sample=1 {result}")

    check("prepare", "completed")
    check("run", "completed")
    check("oracle.rows", "matched")
    check("oracle.count", "matched")
    for stage, detail in (COMPONENT if component else WORKFLOW).receipts.items():
        check(stage, detail)
    check("audit.wrong-answer", "rejected=rows,count")
    return rows


def transcript(rows):
    return "\n".join([*rows, f"CHECK-SUMMARY\tpassed={len(rows)}\tfailed=0", ""])


def test_exact_operation_digest_pairs_for_components_and_workflows():
    contracts = {**ONE, ("read", OTHER): COMPONENT, ("scan", DIGEST): WORKFLOW}
    rows = sample() + sample(digest=OTHER, corpus="django")
    workflow = sample("scan", corpus=None, component=False)
    assert gate.verify_report(contracts, transcript(rows + workflow)) == []
    assert gate.verify_report(contracts, transcript(rows))
    assert gate.verify_report(contracts, transcript(rows + workflow + workflow))
    assert gate.verify_report(contracts, transcript(rows + workflow + sample("other")))
    assert gate.verify_report(contracts, transcript(sample() * 2 + workflow))


@pytest.mark.parametrize("index", range(len(sample())))
def test_missing_or_duplicate_check_is_not_evidence(index):
    rows = sample()
    assert gate.verify_report(ONE, transcript(rows[:index] + rows[index + 1 :]))
    assert gate.verify_report(ONE, transcript(rows[: index + 1] + rows[index:]))


@pytest.mark.parametrize(
    ("before", "after"),
    [
        (DIGEST, OTHER),
        (DIGEST, "invalid"),
        ("PASS", "FAIL"),
        ("PASS", "SKIP"),
        ("prepare", "setup"),
        ("completed", "pending"),
        ("oracle.rows", "oracle.extra"),
        ("matched", "mismatched"),
        ("sample=1", "sample=2"),
        ("corpus=ruff sample=1", "corpus=other sample=1"),
        ("read\taudit.", "other\taudit."),
        ("rejected=rows,count", "rejected="),
        ("rejected=rows,count", "rejected=rows,rows"),
        ("rejected=rows,count", "rejected=rows,undeclared"),
        ("rejected=rows,count", "matched"),
        ("rejected=rows,count", "rejected=rows\textra"),
        (f"passed={len(sample())}", "passed=7"),
        ("failed=0", "failed=1"),
    ],
)
def test_corrupt_transcript_is_rejected(before, after):
    valid = transcript(sample())
    assert before in valid
    assert gate.verify_report(ONE, valid.replace(before, after, 1))


@pytest.mark.parametrize(
    "extra", ["REPLAY\tread", "POINT\tclock", "COUNT\tx", "{}", "CHECK-SUMMARY"]
)
def test_no_performance_output_or_extra_summaries(extra):
    assert gate.verify_report(ONE, transcript([*sample(), extra]))
    assert gate.verify_report(ONE, transcript(sample()) + extra)
    assert gate.verify_report(ONE, "\n".join(sample()))


def test_challenge_cannot_precede_the_positive_control():
    rows = sample()
    rows[-1], rows[-2] = rows[-2], rows[-1]
    assert gate.verify_report(ONE, transcript(rows))


def test_discovery_keeps_both_kinds_and_detects_copied_manifests(tmp_path):
    path = tmp_path / "tests/fixtures/a/case.toml"
    path.parent.mkdir(parents=True)
    path.write_bytes(b"""[operations]
read = 1
scan = 1
[expected_outputs]
read = ["rows", "count"]
scan = ["rows", "count"]
[components]
read = "src/service.rs"
[entry_clocks]
read = "read-clock"
[[points]]
operation = "read"
point = "read-clock"
calls = 1
counts = {rows = 3}
outcomes = {skipped = 0}
""")
    digest = sha256(path.read_bytes()).hexdigest()
    assert gate.inventory(tmp_path) == {
        ("read", digest): COMPONENT,
        ("scan", digest): WORKFLOW,
    }
    assert gate.inventory(tmp_path, "scan") == {("scan", digest): WORKFLOW}
    copy = path.parent.parent / "b/case.toml"
    copy.parent.mkdir()
    copy.write_bytes(path.read_bytes())
    with pytest.raises(ValueError, match="duplicate capture"):
        gate.inventory(tmp_path)


@pytest.mark.parametrize("selected", [None, "read"])
def test_one_text_process_per_package_and_nonzero_exit_is_fatal(monkeypatch, selected):
    commands = []

    def execute(command, **kwargs):
        commands.append(command)
        assert kwargs["env"]["RYO_REPLAY_FORMAT"] == "text"
        assert kwargs["cwd"] == Path("member")
        return CompletedProcess(command, 2, transcript(sample()), "runner failed")

    monkeypatch.setenv("RYO_REPLAY_FORMAT", "bmf")
    monkeypatch.setattr(gate.subprocess, "run", execute)
    errors = gate.audit("runner", Path("member"), ONE, selected)
    suffix = ["--case", "read"] if selected else []
    assert commands == [["runner", "--audit", "--samples", "1", *suffix]]
    assert errors == ["exit 2 runner failed"]


def test_one_wrong_row_is_rejected_even_when_cardinality_still_matches():
    rows = sample()
    rows[-1] = rows[-1].replace("rejected=rows,count", "rejected=rows")
    assert gate.verify_report(ONE, transcript(rows)) == []
    # The clean run still owes both positive decisions.
    assert gate.verify_report(
        ONE, transcript([r for r in rows if "oracle.count" not in r])
    )


@pytest.mark.parametrize(
    ("before", "after"),
    [
        ("expected=true observed=true", "expected=true observed=false"),
        ("expected=1 observed=1", "expected=2 observed=2"),
        ("expected=3 observed=3", "expected=3 observed=4"),
        ("expected=0 observed=0", "expected=0 observed=absent"),
        ("component-dispatch-count", "prepare.component-dispatch-count"),
        ("point.read-clock.calls", "prepare.read.point.read-clock.calls"),
    ],
)
def test_success_label_cannot_hide_bad_or_misplaced_receipt(before, after):
    valid = transcript(sample())
    assert before in valid
    assert gate.verify_report(ONE, valid.replace(before, after, 1))


def test_added_point_or_counter_and_dropped_point_inventory_are_rejected():
    rows = sample()
    call = next(row for row in rows if "read-clock.calls" in row)
    for extra in ("point.other.calls", "point.read-clock.count.other"):
        added = call.replace("point.read-clock.calls", extra)
        assert gate.verify_report(ONE, transcript([*rows[:-1], added, rows[-1]]))
    assert gate.verify_report(
        ONE, transcript([row for row in rows if "\tpoint." not in row])
    )
    # A separate preparation witness may accompany the measured decisions.
    assert (
        gate.verify_report(
            ONE,
            transcript(
                [rows[0], call.replace("point.", "prepare.other.point."), *rows[1:]]
            ),
        )
        == []
    )


def capture_with_points(count, *points):
    return {
        "operations": {"read": count},
        "components": {"read": "src/service.rs"},
        "points": [dict(point, operation="read") for point in points],
    }


def check_recording(contract, receipts):
    rows = sample(component=False)
    rows[-2:-1] = [
        f"CHECK\tPASS\tread\t{stage}\tcorpus=ruff sample=1 {detail}"
        for stage, detail in receipts.items()
    ]
    return gate.verify_report({("read", DIGEST): contract}, transcript(rows))


def test_single_implicit_clock_requires_dispatch_and_legacy_row_counts():
    capture = capture_with_points(
        1, {"point": "clock", "calls": 1, "rows_in": 5, "rows_out": 0}
    )
    contract = recording_contract(capture, "read", OUTPUTS)
    receipts = {
        "point.clock.present": "expected=true observed=true",
        "point.clock.calls": "expected=1 observed=1",
        "point.clock.count.rows_in": "expected=5 observed=5",
        "point.clock.count.rows_out": "expected=0 observed=0",
        "component-entry": "matched",
        "component-dispatch-count": "matched",
    }
    assert not check_recording(contract, receipts)
    for missing in receipts:
        assert check_recording(
            contract, {k: v for k, v in receipts.items() if k != missing}
        )


@pytest.mark.parametrize("operations", [1, 5])
def test_only_a_single_operation_can_lend_an_implicit_multi_point_clock(operations):
    capture = capture_with_points(
        operations,
        {"point": "outer", "calls": 1, "counts": {}},
        {"point": "child", "calls": 5, "counts": {}},
    )
    contract = recording_contract(capture, "read", OUTPUTS)
    receipts = {
        "point.outer.present": "expected=true observed=true",
        "point.outer.calls": "expected=1 observed=1",
        "point.child.present": "expected=true observed=true",
        "point.child.calls": "expected=5 observed=5",
        "component-entry": "matched",
    }
    assert not check_recording(contract, receipts)
    receipts["component-dispatch-count"] = "matched"
    assert bool(check_recording(contract, receipts)) == (operations != 1)
    receipts["component-dispatch-count"] = "unverified"
    assert check_recording(contract, receipts)


def test_explicit_clock_requires_single_call_in_one_component_operation():
    point = {"point": "outer", "calls": 1, "counts": {}}
    duplicate = capture_with_points(1, point, point)
    with pytest.raises(ValueError, match="duplicate point"):
        recording_contract(duplicate, "read", OUTPUTS)
    for count, calls in ((1, 2), (2, 1)):
        capture = capture_with_points(count, dict(point, calls=calls))
        capture["entry_clocks"] = {"read": "outer"}
        with pytest.raises(ValueError, match="enclosing clock|single dispatch"):
            recording_contract(capture, "read", OUTPUTS)


def test_workflow_requires_explicit_quiet_recording_but_a_component_must_enter():
    assert not check_recording(WORKFLOW, WORKFLOW.receipts)
    assert check_recording(WORKFLOW, {})
    assert check_recording(
        WORKFLOW, {**WORKFLOW.receipts, "component-entry": "matched"}
    )
    for points in ([], [{"point": "outcome-only", "calls": 0, "counts": {}}]):
        with pytest.raises(ValueError, match="no recorded calls"):
            recording_contract(capture_with_points(1, *points), "read", OUTPUTS)


def test_explicit_multi_point_clock_requires_its_dispatch_receipt():
    capture = capture_with_points(
        1,
        {"point": "outer", "calls": 1, "counts": {}},
        {"point": "inner", "calls": 3, "counts": {}},
    )
    capture["entry_clocks"] = {"read": "outer"}
    contract = recording_contract(capture, "read", OUTPUTS)
    required = dict(contract.receipts)
    assert not check_recording(contract, required)
    del required["component-dispatch-count"]
    assert check_recording(contract, required)


def test_batch_clock_requires_exactly_one_point_per_operation_and_both_receipts():
    capture = capture_with_points(2, {"point": "item", "calls": 2, "counts": {}})
    capture["batch_clocks"] = {"read": "item"}
    contract = recording_contract(capture, "read", OUTPUTS)
    assert not check_recording(contract, contract.receipts)
    for check in ("component-batch-clock", "component-dispatch-count"):
        receipts = dict(contract.receipts)
        del receipts[check]
        assert check_recording(contract, receipts)
    for invalid in (
        {"operations": {"read": 1}},
        {"operations": {"read": 3}},
        {"components": {}},
        {"batch_clocks": {"read": "wrong"}},
    ):
        with pytest.raises(ValueError, match="invalid batch clock"):
            recording_contract({**capture, **invalid}, "read", OUTPUTS)
