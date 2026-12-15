from dataclasses import replace

import pytest

from ci.scripts.checks.component_replays import verify_report, workload_files
from ci.scripts.checks.replay_evidence import Contract

COMPONENT = Contract(
    frozenset({"value"}),
    {"component-entry": "matched", "component-dispatch-count": "matched"},
)
WORKFLOW = Contract(frozenset({"value"}), {})


def sample(digest, name, answer=True):
    prefix = "CHECK\tPASS\tprobe\t"
    rows = [prefix + f"capture\tcase corpus={name} digest={digest}"]
    rows.extend(
        prefix + f"{stage}\tcorpus={name} sample=1 completed"
        for stage in ("prepare", "run")
    )
    if answer:
        rows.append(prefix + f"oracle.value\tcorpus={name} sample=1 matched")
    rows += [
        prefix + f"component-dispatch-count\tcorpus={name} sample=1 matched",
        prefix + f"component-entry\tcorpus={name} sample=1 matched",
        "OPERATIONS\tprobe\tcount=1",
        f"REPLAY\tprobe\tsample=1\tcorpus={name}\tcapture={digest}\twall_ns=5\tthread_cpu_ns=4",
    ]
    return rows


def finished(rows):
    checks = sum(line.startswith("CHECK\t") for line in rows)
    return "\n".join([*rows, f"CHECK-SUMMARY\tpassed={checks}\tfailed=0"])


def test_each_capture_must_verify_its_own_answer():
    a, b = "a" * 64, "b" * 64
    expected = {a: COMPONENT, b: COMPONENT}
    verify_report("probe", expected, finished(sample(a, "first") + sample(b, "second")))
    with pytest.raises(ValueError, match="named output"):
        verify_report(
            "probe", expected, finished(sample(a, "first") + sample(b, "second", False))
        )


def test_ignored_finish_and_failed_verifier_cannot_pass():
    digest = "a" * 64
    rows = sample(digest, "first")
    with pytest.raises(ValueError, match="summary"):
        verify_report("probe", {digest: COMPONENT}, "\n".join(rows))
    rows.insert(1, "CHECK\tFAIL\tprobe\toracle\tcorpus=first sample=1 no verifier")
    with pytest.raises(ValueError, match="failed"):
        verify_report("probe", {digest: COMPONENT}, finished(rows))


def test_single_call_uses_the_production_clocks():
    digest = "a" * 64
    rows = sample(digest, "worker")
    rows.append("POINT\tworker.fill\tcalls=1\twall_ns=5\tthread_cpu_ns=4")
    contract = replace(COMPONENT, points={"worker.fill": {"calls": "1"}})
    verify_report("probe", {digest: contract}, finished(rows), {digest: "worker.fill"})
    rows[-2] = rows[-2].replace("wall_ns=5", "wall_ns=500")
    with pytest.raises(ValueError, match="did not time"):
        verify_report(
            "probe", {digest: contract}, finished(rows), {digest: "worker.fill"}
        )


def test_nested_clock_must_match_the_verified_enclosing_point_of_its_capture():
    digest = "a" * 64
    rows = sample(digest, "worker")
    rows += [
        "POINT\tchild\tcalls=1\twall_ns=3\tthread_cpu_ns=2",
        "POINT\touter\tcalls=1\twall_ns=5\tthread_cpu_ns=4",
    ]

    def verify(rows):
        verify_report(
            "probe",
            {
                digest: Contract(
                    COMPONENT.outputs,
                    {**COMPONENT.receipts, "component-clock": "matched"},
                    points={k: {"calls": "1"} for k in ("child", "outer")},
                )
            },
            finished(rows),
            {digest: "outer"},
            required_enclosures={digest},
        )

    with pytest.raises(ValueError, match="component-clock"):
        verify(rows)
    rows.insert(
        2, "CHECK\tPASS\tprobe\tcomponent-clock\tcorpus=worker sample=1 matched"
    )
    verify(rows)
    rows[-1] = rows[-1].replace("wall_ns=5", "wall_ns=3")
    with pytest.raises(ValueError, match="production call"):
        verify(rows)


def test_unassigned_operations_keep_their_pinned_captures(tmp_path):
    from hashlib import sha256

    from ci.scripts.checks.component_replays import inventory

    first = tmp_path / "tests/fixtures/a/case.toml"
    second = tmp_path / "tests/fixtures/b/case.toml"
    first.parent.mkdir(parents=True)
    second.parent.mkdir(parents=True)
    first.write_text(
        'files = []\n[operations]\nprobe = 1\nowned = 1\n[components]\nowned = "src/run/service.rs"\n[expected_outputs]\nowned = ["value"]\nprobe = ["value"]\n[[points]]\noperation = "owned"\npoint = "step"\ncalls = 1\ncounts = {}\n'
    )
    second.write_text(
        '[operations]\nprobe = 3\n[expected_outputs]\nprobe = ["value"]\n'
    )
    expected = {
        sha256(p.read_bytes()).hexdigest(): Contract(
            frozenset({"value"}),
            {"points": "no points expected or observed"},
            operations=1 if p == first else 3,
        )
        for p in [first, second]
    }
    assert inventory(tmp_path)[1] == {"probe": expected}
    assert inventory(tmp_path, "owned")[1] == {}
    assert inventory(tmp_path, "probe")[1] == {"probe": expected}

    second.write_text(
        '[operations]\nowned = 3\n[expected_outputs]\nowned = ["value"]\n'
    )
    with pytest.raises(ValueError, match="inconsistent"):
        inventory(tmp_path)


def test_workflow_replay_must_check_each_answer_and_cannot_replace_component():
    from ci.scripts.checks.component_replays import verify_workflow

    a, b = "a" * 64, "b" * 64
    expected = {a: WORKFLOW, b: WORKFLOW}

    def workflow(rows):
        return finished([line for line in rows if "component-" not in line])

    valid = workflow(sample(a, "first") + sample(b, "second"))
    verify_workflow("probe", expected, valid)
    with pytest.raises(ValueError, match="entry"):
        verify_report("probe", expected, valid)
    with pytest.raises(ValueError, match="named output"):
        verify_workflow(
            "probe", expected, workflow(sample(a, "first") + sample(b, "second", False))
        )
    with pytest.raises(ValueError, match="expected"):
        verify_workflow("probe", expected, workflow(sample(a, "first")))


@pytest.mark.parametrize("suffix", [".fill", ".fill_key"])
def test_nested_provider_fills_keep_the_outer_production_clock(tmp_path, suffix):
    from ci.scripts.checks.component_replays import inventory

    operation = "fill.read" if suffix == ".fill" else "fill.read.key"
    point = "Item" + suffix
    fixture = tmp_path / "tests/fixtures/case.toml"
    fixture.parent.mkdir(parents=True)
    fixture.write_text(
        f"""
files = []
[components]
"{operation}" = "src/domain/relations/collections/relations/read/item.rs"
[expected_outputs]
"{operation}" = ["value"]
[operations]
"{operation}" = 1
[[points]]
operation = "{operation}"
point = "reader.batch"
calls = 1
counts = {{}}
[[points]]
operation = "{operation}"
point = "{point}"
calls = 1
counts = {{}}
"""
    )
    capture = inventory(tmp_path)[0][operation]["case.toml"]
    rows = [s.replace("probe", operation) for s in sample(capture.digest, "worker")]
    rows += [
        "POINT\treader.batch\tcalls=1\twall_ns=3\tthread_cpu_ns=2",
        f"POINT\t{point}\tcalls=1\twall_ns=5\tthread_cpu_ns=4",
    ]

    def verify():
        verify_report(
            operation,
            {capture.digest: replace(COMPONENT, points=capture.contract.points)},
            finished(rows),
            {capture.digest: capture.single_point} if capture.single_point else {},
        )

    verify()
    rows[-3] = rows[-3].replace("wall_ns=5", "wall_ns=3")
    with pytest.raises(ValueError, match="did not time"):
        verify()

    for bad in (
        fixture.read_text().replace(point, "reader.helper"),
        fixture.read_text().replace("reader.batch", "Other.fill"),
        fixture.read_text().replace("calls = 1", "calls = 2"),
        fixture.read_text().replace(f'"{operation}" = 1', f'"{operation}" = 2'),
        fixture.read_text() + f'\n[entry_clocks]\n"{operation}" = "reader.batch"\n',
    ):
        fixture.write_text(bad)
        with pytest.raises(ValueError, match="production fill"):
            inventory(tmp_path)


def test_batch_outside_the_provider_fill_selectors_keeps_its_own_clock():
    from ci.scripts.checks.provider_key_replays import fill_clock

    points = [{"point": "Item.fill", "calls": 2}]
    assert fill_clock("query.batch", 2, points, "outer") is None


@pytest.mark.parametrize(
    "name", ["input", "session.v2", "trace.json", ".env", "x.y/data"]
)
def test_dotted_native_captures_keep_their_identity(name):
    original = {"path": name, "sha256": "same", "roles": ["input"]}
    native = dict(original, path=name + ".capture")
    files = workload_files("case.toml", [original])
    assert workload_files("case.toml", [native]) != files
    assert workload_files("case.toml", [dict(native, literal_path=name)]) == files


@pytest.mark.parametrize("name", ["else", "other/data", "", None, "data.capture"])
def test_literal_storage_cannot_remap_or_strip_arbitrary_names(name):
    file = {
        "path": "data.capture",
        "literal_path": name,
        "sha256": "same",
        "roles": ["input"],
    }
    with pytest.raises(ValueError, match="invalid literal_path"):
        workload_files("case.toml", [file])


@pytest.mark.parametrize("component", [False, True])
def test_measured_run_requires_every_declared_output_once(tmp_path, component):
    from ci.scripts.checks.component_replays import inventory, verify_workflow

    path = tmp_path / "tests/fixtures/case.toml"
    path.parent.mkdir(parents=True)
    path.write_text(
        'files = []\n[operations]\nprobe = 1\n[expected_outputs]\nprobe = ["value", "order"]\n'
        + ('[components]\nprobe = "src/probe/service.rs"\n' if component else "")
        + '[[points]]\noperation = "probe"\npoint = "step"\ncalls = 1\ncounts = {}\n'
    )
    operations, workflows = inventory(tmp_path)
    if component:
        capture = operations["probe"]["case.toml"]
        digest = capture.digest
        expected = {digest: capture.contract}
        verify = verify_report
    else:
        expected = workflows["probe"]
        (digest,) = expected
        verify = verify_workflow

    rows = sample(digest, "case")
    if not component:
        rows = [row for row in rows if "component-" not in row]
    for name, value in (("present", "true"), ("calls", "1")):
        rows.insert(
            -2,
            f"CHECK\tPASS\tprobe\tpoint.step.{name}\tcorpus=case sample=1 expected={value} observed={value}",
        )
    row = "CHECK\tPASS\tprobe\toracle.order\tcorpus=case sample=1 matched"
    valid = [
        *rows[:-2],
        row,
        *rows[-2:],
        "POINT\tstep\tcalls=1\twall_ns=5\tthread_cpu_ns=4",
    ]
    verify("probe", expected, finished(valid))
    for invalid in (
        [s for s in valid if "oracle.order" not in s],
        [s for s in valid if "point.step.calls" not in s],
        [s for s in valid if "\trun\t" not in s],
        [*valid[:-3], row, *valid[-3:]],
        valid[:-1],
        [*valid, valid[-1]],
        [s.replace("count=1", "count=2") for s in valid],
        [s.replace("calls=1", "calls=2") for s in valid],
        [s.replace("wall_ns=5", "wall_ns=5\twall_ns=6") for s in valid],
        [s.replace("thread_cpu_ns=4", "thread_cpu_ns=-4") for s in valid],
        [s.replace("oracle.order", "oracle.extra") for s in valid],
        [s.replace("probe", "other") if s == row else s for s in valid],
        [*valid, row],
        [*valid, "REPLAY\tother\tsample=1"],
    ):
        with pytest.raises(ValueError):
            verify("probe", expected, finished(invalid))


def test_byte_identical_manifests_are_ambiguous_in_both_readers(tmp_path):
    from ci.scripts.checks import component_replays, replay_audit

    for name in ("first", "second"):
        path = tmp_path / "tests/fixtures" / name / "case.toml"
        path.parent.mkdir(parents=True)
        path.write_text(
            '[operations]\nscan = 1\n[expected_outputs]\nscan = ["count"]\n'
        )
    for reader in (component_replays, replay_audit):
        with pytest.raises(ValueError, match="duplicate capture"):
            reader.inventory(tmp_path)


def test_batch_clock_matches_both_production_durations():
    digest = "a" * 64
    rows = sample(digest, "worker")
    rows.insert(
        3, "CHECK\tPASS\tprobe\tcomponent-batch-clock\tcorpus=worker sample=1 matched"
    )
    rows[-2] = "OPERATIONS\tprobe\tcount=2"
    rows.append("POINT\tworker.fill\tcalls=2\twall_ns=5\tthread_cpu_ns=4")
    contract = replace(
        COMPONENT,
        points={"worker.fill": {"calls": "2"}},
        operations=2,
        batch_clock="worker.fill",
        receipts={**COMPONENT.receipts, "component-batch-clock": "matched"},
    )
    verify_report("probe", {digest: contract}, finished(rows))
    for clock in ("wall_ns", "thread_cpu_ns"):
        changed = rows.copy()
        changed[-2] = rows[-2].replace(f"{clock}=", f"{clock}=9")
        with pytest.raises(ValueError, match="did not time the production batch"):
            verify_report("probe", {digest: contract}, finished(changed))
