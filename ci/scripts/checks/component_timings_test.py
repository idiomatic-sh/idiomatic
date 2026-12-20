import json
import sys
from collections import Counter, defaultdict
from dataclasses import replace
from hashlib import sha256

import pytest
import tomllib

from ci.scripts.checks import component_timings as timings
from ci.scripts.checks.component_timings import (
    ComponentCapture,
    Contract,
    captures,
)

COMPONENT = Contract()


def stub_verifier(directory, operation, transcript):
    """Lightweight unit-test verifier double; real verification lives in Rust `ryo-replay`."""
    if "\toracle.value\t" not in transcript:
        raise ValueError("incomplete named output checks")
    return None


def stub_inventory_loader(directory, selected=None):
    """Lightweight unit-test inventory double so root CI pytest needs no Rust toolchain build."""
    fixture_dir = directory / "tests/fixtures"
    operations = defaultdict(dict)
    for manifest in sorted(fixture_dir.rglob("case.toml")):
        raw = manifest.read_bytes()
        digest = sha256(raw).hexdigest()
        capture = tomllib.loads(raw.decode())
        for operation, source in capture.get("components", {}).items():
            if selected and operation != selected:
                continue
            points = [
                p for p in capture.get("points", []) if p["operation"] == operation
            ]
            entry = capture.get("entry_clocks", {}).get(operation)
            single = entry or (
                points[0]["point"]
                if len(points) == 1 and points[0]["calls"] == 1
                else None
            )
            artifacts = []
            seen = set()
            for file in capture["files"]:
                path = file["path"]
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
            scoped = {
                "format": capture.get("format", 1),
                "operations": capture["operations"][operation],
                "files": sorted(artifacts),
            }
            workload = sha256(
                json.dumps(scoped, sort_keys=True, default=str).encode()
            ).hexdigest()
            stored_workload = None
            if any("literal_path" in f for f in capture["files"]):
                scoped["files"] = sorted(
                    (f["path"], f["sha256"], sorted(f["roles"]))
                    for f in capture["files"]
                )
                stored_workload = sha256(
                    json.dumps(scoped, sort_keys=True, default=str).encode()
                ).hexdigest()
            point_summary = tuple(
                (
                    p["point"],
                    tuple(sorted((k, str(v)) for k, v in p.get("counts", {}).items())),
                )
                for p in points
            )
            operations[operation][manifest.relative_to(fixture_dir).as_posix()] = (
                ComponentCapture(
                    digest,
                    workload,
                    source,
                    single,
                    any(p["point"].endswith(".fill_key") for p in points),
                    tuple((p["point"], p["calls"]) for p in points if p["calls"] > 0),
                    Contract(
                        outputs=frozenset(
                            capture.get("expected_outputs", {}).get(operation, ())
                        ),
                        points=point_summary,
                        batch_clock=capture.get("batch_clocks", {}).get(operation),
                    ),
                    entry,
                    stored_workload,
                )
            )
    return operations


@pytest.fixture(autouse=True)
def _mock_rust_verifier(monkeypatch):
    monkeypatch.setattr(timings, "default_verifier", lambda target_dir=None: stub_verifier)
    monkeypatch.setattr(
        timings, "default_inventory_loader", lambda target_dir=None: stub_inventory_loader
    )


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

FIXTURE = "group/corpus/case.toml"
KEY = (FIXTURE, "operation", "wall_ns")
POINT = (FIXTURE, "point.probe", "thread_cpu_ns")
DIGEST = "d" * 64
CAPTURE = ComponentCapture(
    DIGEST, "same", "src/x/service.rs", None, False, (), COMPONENT
)


def test_stable_and_isolated_scheduler_noise():
    calls = Counter()

    def measure(arm):
        calls[arm] += 1
        return {KEY: 30_000 if arm and calls[arm] == 3 else 10_000}

    assert not timings.compare("probe", measure, {FIXTURE})
    assert calls == {0: 6, 1: 6}


@pytest.mark.parametrize("slower", [KEY, POINT])
def test_two_independent_blocks_detect_either_clock(slower):
    calls = []

    def measure(arm):
        calls.append(arm)
        return {
            key: 75_000 if key == slower and arm else 50_000 for key in (KEY, POINT)
        }

    assert timings.compare("probe", measure, {FIXTURE})
    assert calls[2:4] == [0, 1]
    assert calls[12:14] == [1, 0]


def test_burst_in_first_block_must_recur_in_second():
    calls = Counter()

    def measure(arm):
        calls[arm] += 1
        return {KEY: 75_000 if arm and calls[arm] <= 6 else 50_000}

    assert not timings.compare("probe", measure, {FIXTURE})
    assert calls == {0: 11, 1: 11}


def test_submicrosecond_clock_jitter():
    assert not timings.deterioration({KEY: [(200, 500)] * 5})
    # Observed stable-source captures across independently linked LTO=off binaries.
    assert not timings.deterioration({KEY: [(3_100, 4_000)] * 5})
    assert not timings.deterioration({KEY: [(1_248, 4_474)] * 5})
    assert not timings.deterioration({KEY: [(3_085, 5_388)] * 5})
    # Material regression above the 10us floor still fails, and exact boundaries hold.
    assert not timings.deterioration({KEY: [(0, 10_000)] * 5})
    assert timings.deterioration({KEY: [(0, 10_001)] * 5}) == {KEY}
    assert not timings.deterioration({KEY: [(40_000, 50_000)] * 5})
    assert timings.deterioration({KEY: [(40_000, 50_001)] * 5}) == {KEY}
    assert timings.deterioration({KEY: [(50_000, 65_000)] * 5}) == {KEY}


def test_workload_identity_separates_new_changed_and_removed_captures():
    original = {FIXTURE: CAPTURE}
    assert timings.common_captures(original, original | {"new": CAPTURE}) == {
        FIXTURE: FIXTURE
    }
    assert not timings.common_captures(
        original, {FIXTURE: replace(CAPTURE, workload="other")}
    )
    assert timings.common_captures(original, {"renamed": CAPTURE}) == {
        FIXTURE: "renamed"
    }


def test_swapped_workloads_follow_their_inputs_and_ambiguous_moves_fail():
    other = replace(CAPTURE, workload="other")
    assert timings.common_captures(
        {"a": CAPTURE, "b": other}, {"a": other, "b": CAPTURE}
    ) == {"a": "b", "b": "a"}
    with pytest.raises(ValueError, match="ambiguous moved workload"):
        timings.common_captures({"a": CAPTURE}, {"b": CAPTURE, "c": CAPTURE})


def test_sibling_selector_edit_preserves_scope_and_artifact_edit_changes_it(tmp_path):
    path = tmp_path / "tests/fixtures" / FIXTURE
    path.parent.mkdir(parents=True)
    fixture = """[[files]]
path = "capture"
roles = ["input", "expected"]
sha256 = "pinned"
[components]
probe = "src/probe/service.rs"
[expected_outputs]
probe = ["value"]
sibling = ["value"]
[[points]]
operation = "probe"
point = "probe"
calls = 1
counts = {}
[operations]
probe = 1
"""
    path.write_text(fixture)
    original = captures(tmp_path)["probe"][FIXTURE]
    path.write_text(fixture + "sibling = 2\n")
    sibling = captures(tmp_path)["probe"][FIXTURE]
    assert sibling.digest != original.digest and sibling.workload == original.workload
    path.write_text(fixture.replace("pinned", "changed"))
    assert captures(tmp_path)["probe"][FIXTURE].workload != original.workload


def test_literal_capture_storage_rename_keeps_only_identical_work_priceable(tmp_path):
    path = tmp_path / "tests/fixtures" / FIXTURE
    path.parent.mkdir(parents=True)
    original = """[[files]]
path = "source/input.ts"
roles = ["input"]
sha256 = "source"
[[files]]
path = "expected.txt"
roles = ["expected"]
sha256 = "answer"
[components]
probe = "src/probe/service.rs"
[expected_outputs]
probe = ["value"]
sibling = ["value"]
[[points]]
operation = "probe"
point = "probe"
calls = 2
counts = {}
[operations]
probe = 1
"""

    def read(manifest):
        path.write_text(manifest)
        return captures(tmp_path)["probe"]

    baseline = read(original)
    partial = original.replace(
        'path = "source/input.ts"',
        'path = "source/input.ts.capture"\nliteral_path = "source/input.ts"',
    )
    assert timings.common_captures(baseline, read(partial)) == {FIXTURE: FIXTURE}
    renamed = partial.replace(
        'path = "expected.txt"',
        'path = "expected.txt.capture"\nliteral_path = "expected.txt"',
    )
    stored = read(renamed.replace("literal_path", "unused"))
    assert not timings.common_captures(baseline, stored)
    candidate = read(renamed)
    assert timings.common_captures(stored, candidate) == {FIXTURE: FIXTURE}
    assert baseline[FIXTURE].digest != candidate[FIXTURE].digest
    assert timings.common_captures(baseline, candidate) == {FIXTURE: FIXTURE}

    for old, new in [
        ('sha256 = "source"', 'sha256 = "other"'),
        ('sha256 = "answer"', 'sha256 = "other"'),
        ('["expected"]', '["input"]'),
        ("source/", "other/"),
        ("input.ts", "input.js"),
        ("expected.txt", "other.txt"),
        ("probe = 1", "probe = 2"),
    ]:
        assert not timings.common_captures(baseline, read(renamed.replace(old, new)))
    with pytest.raises(ValueError, match="ambiguous workload artifact"):
        read(renamed.replace("expected.txt", "source/input.ts"))
    with pytest.raises(ValueError, match="invalid literal_path"):
        read(renamed.replace("input.ts.capture", "input.ts.capture.capture"))


def test_missing_and_unstable_points_fail_closed():
    with pytest.raises(ValueError, match="timed points"):
        timings.window(lambda arm: {KEY: 10} if arm else {POINT: 10}, {FIXTURE}, 0)
    count = Counter()

    def unstable(arm):
        count[arm] += 1
        return {KEY if count[arm] == 1 else POINT: 10}

    with pytest.raises(ValueError, match="unstable"):
        timings.window(unstable, {FIXTURE}, 0)


def test_duplicate_and_invalid_clocks_cannot_be_scored():
    output = finished(sample(DIGEST, "corpus"))
    row = "POINT\tprobe\tcalls=1\twall_ns=3\tthread_cpu_ns=2"
    fixtures = {FIXTURE: CAPTURE}
    assert timings.read_clocks("probe", fixtures, output)[KEY] == 5
    for invalid in (
        output + "\n" + row + "\n" + row,
        output.replace("wall_ns=5", "wall_ns=-1"),
    ):
        with pytest.raises(ValueError, match="duplicate or negative"):
            timings.read_clocks("probe", fixtures, invalid)


def test_missing_answer_blocks_timing_even_for_successful_process(
    monkeypatch, tmp_path
):
    monkeypatch.setattr(
        "subprocess.check_output",
        lambda *a, **k: finished(sample(DIGEST, "corpus", answer=False)),
    )
    with pytest.raises(ValueError, match="named output"):
        timings.collect(["binary"], [tmp_path], "probe", [{FIXTURE: CAPTURE}], 0)


def test_point_calls_must_match_manifest_even_if_both_arms_omit_them():
    fixtures = {FIXTURE: replace(CAPTURE, point_calls=(("probe", 2),))}
    output = finished(sample(DIGEST, "corpus"))
    for rows in (
        output,
        output + "\nPOINT\tprobe\tcalls=1\twall_ns=3\tthread_cpu_ns=2",
    ):
        with pytest.raises(ValueError, match="point calls"):
            timings.read_clocks("probe", fixtures, rows)


def test_sub_resolution_sample_can_still_expose_a_slowdown():
    output = finished(sample(DIGEST, "corpus")).replace("wall_ns=5", "wall_ns=0")
    assert timings.read_clocks("probe", {FIXTURE: CAPTURE}, output)[KEY] == 0
    assert timings.compare("probe", lambda arm: {KEY: 11_000 * arm}, {FIXTURE})


def test_baseline_without_compatible_verifier_is_unpriced(tmp_path):
    path = tmp_path / "ci/scripts/checks/component_replays.py"
    path.parent.mkdir(parents=True)
    path.write_text("def verify_report(operation, expected, stdout): pass")
    assert timings.reference_verifier(tmp_path) is None


def test_rust_backed_baseline_uses_native_verifier(tmp_path):
    cli = tmp_path / "tools/perf/runners/replay/src/bin/ryo_replay.rs"
    cli.parent.mkdir(parents=True)
    cli.write_text("fn main() {}\n")
    verifier = timings.reference_verifier(tmp_path)
    assert callable(verifier) and not isinstance(verifier, tuple)


def test_legacy_baseline_with_captures_uses_its_own_full_contracts(tmp_path):
    checks = tmp_path / "ci/scripts/checks"
    checks.mkdir(parents=True)
    (checks / "component_replays.py").write_text(
        "from dataclasses import dataclass\n"
        "@dataclass(frozen=True)\n"
        "class LegacyContract:\n"
        "    receipts: dict\n"
        "    operations: int\n"
        "@dataclass(frozen=True)\n"
        "class LegacyCapture:\n"
        "    digest: str\n"
        "    contract: LegacyContract\n"
        "    single_point: str | None = None\n"
        "    entry_clock: str | None = None\n"
        "    keyed: bool = False\n"
        "def captures(directory, selected=None):\n"
        "    return {'probe': {'case.toml': LegacyCapture('d'*64, LegacyContract({'component-entry': 'matched'}, 1))}}\n"
        "def verify_report(operation, contracts, stdout, single_points=None, *, required_enclosures=()):\n"
        "    c = contracts['d'*64]\n"
        "    assert c.receipts == {'component-entry': 'matched'} and c.operations == 1\n"
        "def dispatched_key(text, *, required=False):\n"
        "    return 'legacy-key'\n"
    )
    verifier = timings.reference_verifier(tmp_path)
    assert callable(verifier) and not isinstance(verifier, tuple)
    assert verifier(tmp_path, "probe", "transcript") == "legacy-key"


def test_pr_base_and_push_before_are_taken_from_ci_event(tmp_path, monkeypatch):
    path = tmp_path / "event.json"
    monkeypatch.setenv("GITHUB_EVENT_PATH", str(path))
    path.write_text('{"pull_request":{"base":{"sha":"pr-base"}},"before":"push-base"}')
    assert timings.base_revision() == "pr-base"
    path.write_text('{"before":"push-base"}')
    assert timings.base_revision() == "push-base"


def test_new_instrumentation_preserves_common_timed_work():
    before = replace(CAPTURE, single_point="outer", point_calls=(("outer", 1),))
    after = replace(before, single_point=None, point_calls=(("outer", 1), ("inner", 5)))
    assert timings.matched_scopes(
        ({FIXTURE: before}, {FIXTURE: after}), {FIXTURE: FIXTURE}
    ) == {(FIXTURE, "point.outer")}


@pytest.mark.parametrize(("ns", "result"), [(50_000, 0), (70_000, 1)])
@pytest.mark.parametrize("moved", [False, True])
def test_gate_exit_for_stable_and_slower_verified_processes(
    tmp_path, monkeypatch, ns, result, moved, capsys
):
    def inventory(root, *_):
        path = (
            "moved/case.toml" if moved and root.parents[1].name == "head" else FIXTURE
        )
        # A later package can fill Asymptote's entire diagnostic tail with build output.
        return {
            "pkg": ({}, tmp_path, {"probe": {path: CAPTURE}}),
            "later": ({}, tmp_path, {"probe": {path: CAPTURE}}),
        }

    monkeypatch.setattr(timings, "workspace_members", lambda _: {})
    monkeypatch.setattr(timings, "inventory", inventory)
    monkeypatch.setattr(timings, "reference_verifier", lambda _: stub_verifier)

    builds = Counter()

    def build(root, *_):
        arm = root.parents[1].name
        builds[arm] += 1
        for i in range(25):
            print(f"Compiling dependency {i}", file=sys.stderr)
        return arm if builds[arm] == 1 else "later"

    monkeypatch.setattr(timings, "build_binary", build)

    def receipt(command, **kwargs):
        cost = ns if command[0] == "head" else 50_000
        rows = finished(sample(DIGEST, "corpus"))
        return rows.replace("wall_ns=5", f"wall_ns={cost}")

    monkeypatch.setattr("subprocess.check_output", receipt)
    assert (
        timings.run(tmp_path / "base", tmp_path / "head", tmp_path, "pkg", "probe")
        == result
    )
    output = capsys.readouterr()
    if result:
        path = "moved/case.toml" if moved else FIXTURE
        tail = "\n".join(output.err.splitlines()[-20:])
        assert f"REGRESSION pkg/probe {path} operation wall_ns" in tail
        assert "50000" in output.err and "70000" in output.err
        assert "REGRESSION" in output.out
    else:
        assert "REGRESSION" not in output.err


def test_old_dispatch_api_is_unpriced(tmp_path):
    path = tmp_path / "ci/scripts/checks/component_replays.py"
    path.parent.mkdir(parents=True)
    path.write_text(
        "def verify_report(op, expected, text, single_points=None): pass\ndef dispatched_key(text): pass"
    )
    assert timings.reference_verifier(tmp_path) is None


@pytest.mark.parametrize("calls", [None, 0, 1, 2, 3])
@pytest.mark.parametrize("destination", [FIXTURE, "moved/case.toml"])
def test_surviving_outer_clock_does_not_hide_a_removed_inner_point(
    tmp_path, monkeypatch, calls, capsys, destination
):
    def inventory(root, *_):
        before = root.parents[1].name == "base"
        count = 2 if before else calls
        points = (("outer", 1),) + ((("inner", count),) if count is not None else ())
        case = replace(CAPTURE, single_point="outer", point_calls=points)
        path = FIXTURE if before else destination
        return {"pkg": ({}, tmp_path, {"probe": {path: case}})}

    monkeypatch.setattr(timings, "workspace_members", lambda _: {})
    monkeypatch.setattr(timings, "inventory", inventory)
    monkeypatch.setattr(timings, "build_binary", lambda *_: "binary")
    monkeypatch.setattr(timings, "reference_verifier", lambda *_: object())
    monkeypatch.setattr(timings, "compare", lambda *_: False)
    status = timings.run(tmp_path / "base", tmp_path / "head", tmp_path, None, None)
    diagnostic = capsys.readouterr().err
    if calls:
        assert status == 0 and not diagnostic
    else:
        assert status == 1
        assert f"UNPRICED pkg/probe/{destination} point.inner calls=2" in diagnostic


@pytest.mark.parametrize(
    "loss", ["changed", "retired", "package", "protocol", "boundary"]
)
def test_a_priceable_sibling_cannot_mask_loss_of_an_existing_workload(
    tmp_path, monkeypatch, loss, capsys
):
    def inventory(root, *_):
        cases = {"stable": {FIXTURE: CAPTURE}, "probe": {FIXTURE: CAPTURE}}
        packages = {"pkg": ({}, tmp_path, cases)}
        if root.parents[1].name == "base":
            if loss == "package":
                packages["removed"] = ({}, tmp_path, cases)
        elif loss == "retired":
            del cases["probe"]
        elif loss == "changed":
            cases["probe"][FIXTURE] = replace(CAPTURE, workload="different")
        elif loss == "boundary":
            cases["probe"][FIXTURE] = replace(CAPTURE, single_point="outer")
        return packages

    monkeypatch.setattr(timings, "workspace_members", lambda _: {})
    monkeypatch.setattr(timings, "inventory", inventory)
    monkeypatch.setattr(timings, "build_binary", lambda *_: "binary")
    monkeypatch.setattr(
        timings,
        "reference_verifier",
        lambda *_: None if loss == "protocol" else stub_verifier,
    )
    monkeypatch.setattr(timings, "compare", lambda *_: False)
    assert timings.run(tmp_path / "base", tmp_path / "head", tmp_path, None, None) != 0
    diagnostic = capsys.readouterr().err
    expected = {
        "protocol": "compatible baseline verifier",
        "package": "RETIRED package removed",
        "retired": "RETIRED pkg/probe",
        "changed": "UNPRICED pkg/probe/",
        "boundary": "UNPRICED pkg/probe/",
    }
    assert expected[loss] in diagnostic


def test_first_capture_can_establish_a_baseline(tmp_path, monkeypatch):
    def inventory(root, *_):
        if root.parents[1].name == "base":
            return {}
        return {"pkg": ({}, tmp_path, {"probe": {FIXTURE: CAPTURE}})}

    monkeypatch.setattr(timings, "workspace_members", lambda _: {})
    monkeypatch.setattr(timings, "inventory", inventory)
    assert timings.run(tmp_path / "base", tmp_path / "head", tmp_path, None, None) == 0


@pytest.mark.parametrize("move", [False, True])
def test_removing_a_comparison_and_its_declaration_is_a_regression(tmp_path, move):
    baseline = tmp_path / "base"
    candidate = tmp_path / "head"

    def write(root, directory, outputs):
        manifest = root / "crates/demo/tests/fixtures" / directory / "case.toml"
        manifest.parent.mkdir(parents=True, exist_ok=True)
        (root / "crates/demo/Cargo.toml").write_text('[package]\nname = "demo"\n')
        manifest.write_text(f"""[[files]]
path = "payload"
roles = ["input", "expected"]
sha256 = "same"
[operations]
probe = 1
[expected_outputs]
probe = {outputs}
""")

    write(baseline, "example", ["row-count", "cell-values"])
    directory = "moved" if move else "example"
    write(candidate, directory, ["row-count"])
    write(candidate, "sibling", ["row-count", "cell-values"])
    write(baseline, "sibling", ["row-count", "cell-values"])
    with pytest.raises(ValueError, match="cell-values"):
        timings.verify_output_coverage(baseline, candidate)
    write(candidate, directory, ["row-count", "cell-values", "order"])
    timings.verify_output_coverage(baseline, candidate)


def test_workflow_contracts_follow_the_package_and_input_even_across_swaps(tmp_path):
    def write(root, crate, case, digest, output):
        package = root / "crates/workflows" / crate
        manifest = package / "tests/fixtures" / case / "case.toml"
        manifest.parent.mkdir(parents=True, exist_ok=True)
        (package / "Cargo.toml").write_text('[package]\nname = "workflow"\n')
        manifest.write_text(f'''[[files]]
path = "data"
roles = ["input", "expected"]
sha256 = "{digest}"
[operations]
run = 1
[expected_outputs]
run = ["{output}"]
''')
        return manifest

    base, head = tmp_path / "base", tmp_path / "head"
    write(base, "old", "a", "first", "rows")
    write(base, "old", "b", "first", "cells")
    write(base, "old", "c", "second", "ids")
    write(head, "new", "d", "first", "rows")
    write(head, "new", "e", "first", "cells")
    case = write(head, "new", "f", "second", "ids")
    timings.verify_output_coverage(base, head)
    case.unlink()
    with pytest.raises(ValueError, match="ids"):
        timings.verify_output_coverage(base, head)
    write(head, "new", "f", "first", "ids")
    with pytest.raises(ValueError, match="second"):
        timings.verify_output_coverage(base, head)
    case.write_text(case.read_text().replace('"input", ', ""))
    with pytest.raises(ValueError, match="lacks a pinned input"):
        timings.verify_output_coverage(base, head)


def test_selecting_one_case_does_not_disable_output_coverage(tmp_path, monkeypatch):
    def missing(*_):
        raise ValueError("missing expected outputs")

    monkeypatch.setattr(timings, "workspace_members", lambda _: {})
    monkeypatch.setattr(timings, "verify_output_coverage", missing)
    with pytest.raises(ValueError, match="missing expected outputs"):
        timings.run(tmp_path / "base", tmp_path / "head", tmp_path, "pkg", "probe")


def test_consecutive_baselines_import_their_own_dispatch_helpers(tmp_path):
    def load(revision):
        root = tmp_path / revision
        checks = root / "ci/scripts/checks"
        checks.mkdir(parents=True)
        (checks / "provider_key_replays.py").write_text(
            f"def dispatched_key(text, *, required=False): return {revision!r}\n"
        )
        (checks / "component_replays.py").write_text(
            "from .provider_key_replays import dispatched_key\n"
            "def verify_report(op, expected, text, single_points=None): pass\n"
        )
        _, dispatch = timings.reference_verifier(root)
        return dispatch

    before = set(sys.modules)
    first = load("first")
    second = load("second")
    assert first("") == "first"
    assert second("") == "second"
    assert not any(
        name.startswith("_ryo_reference_checks") for name in set(sys.modules) - before
    )


@pytest.mark.parametrize("legacy", [False, True])
def test_baseline_receives_its_own_manifest_in_its_own_format(tmp_path, legacy):
    path = tmp_path / "ci/scripts/checks/component_replays.py"
    path.parent.mkdir(parents=True)
    parameter = "expected" if legacy else "contracts"
    path.write_text(
        "def dispatched_key(text, *, required=False): pass\n"
        f"def verify_report(operation, {parameter}, stdout, single_points=None):\n"
        f"    return {parameter}\n"
    )
    verify, _ = timings.reference_verifier(tmp_path)
    contracts = {DIGEST: COMPONENT}
    assert verify("probe", contracts, "") == (
        Counter([DIGEST]) if legacy else contracts
    )


def test_selecting_batch_clocks_retains_comparable_production_points():
    before = replace(CAPTURE, point_calls=(("item", 3),))
    after = replace(before, contract=replace(COMPONENT, batch_clock="item"))
    assert timings.matched_scopes(
        ({FIXTURE: before}, {FIXTURE: after}), {FIXTURE: FIXTURE}
    ) == {(FIXTURE, "point.item")}
    assert timings.matched_scopes(
        ({FIXTURE: after}, {FIXTURE: after}), {FIXTURE: FIXTURE}
    ) == {(FIXTURE, "operation"), (FIXTURE, "point.item")}


def write_component(root, package, path, operation="probe", payload="payload"):
    directory = root / "crates" / package
    manifest = directory / "tests/fixtures" / path / "case.toml"
    manifest.parent.mkdir(parents=True, exist_ok=True)
    (directory / "Cargo.toml").write_text(f'[package]\nname = "{package}"\n')
    manifest.write_text(f'''[[files]]
path = "input.bin"
roles = ["input"]
sha256 = "{payload}"
[[files]]
path = "answer.txt"
roles = ["expected"]
sha256 = "answer"
[operations]
{operation} = 1
[expected_outputs]
{operation} = ["value"]
[components]
{operation} = "src/index/service.rs"
[[points]]
operation = "{operation}"
point = "index.run"
calls = 1
counts = {{}}
''')
    return manifest


@pytest.mark.parametrize(
    ("before", "after"),
    [
        ('sha256 = "payload"', 'sha256 = "changed"'),
        ('sha256 = "answer"', 'sha256 = "changed"'),
        ('path = "answer.txt"', 'path = "other.txt"'),
        ('["expected"]', '["input", "expected"]'),
        ('["value"]', '["other"]'),
        ('["value"]', '["value", "other"]'),
        ('"src/index/service.rs"', '"src/other/service.rs"'),
        ('point = "index.run"', 'point = "index.other"'),
        ("counts = {}", "counts = { rows = 1 }"),
        ("calls = 1", "calls = 2"),
        ("counts = {}", 'counts = {}\n[entry_clocks]\nprobe = "index.run"'),
        ('[components]\nprobe = "src/index/service.rs"', ""),
    ],
)
def test_changed_component_cannot_claim_another_packages_checks(
    tmp_path, before, after
):
    base, head = tmp_path / "base", tmp_path / "head"
    write_component(base, "original", "index/first")
    target = write_component(head, "extracted", "other/first")
    target.write_text(target.read_text().replace(before, after))
    with pytest.raises(ValueError, match="removed expected outputs"):
        timings.verify_output_coverage(base, head)


@pytest.mark.parametrize("arm", ["base", "head"])
@pytest.mark.parametrize("conflict", ["sibling", "same-workload", "extra-workload"])
def test_package_move_requires_one_owner_and_a_bijection(tmp_path, arm, conflict):
    base, head = tmp_path / "base", tmp_path / "head"
    write_component(base, "original", "first")
    write_component(head, "extracted", "moved")
    package = "original" if arm == "base" else "extracted"
    other = write_component(
        tmp_path / arm,
        "unrelated" if conflict == "sibling" else package,
        "second",
        payload="other" if conflict == "extra-workload" else "payload",
    )
    other.write_text(other.read_text() + "# independent manifest\n")
    with pytest.raises(
        ValueError, match="removed expected outputs|ambiguous moved workload"
    ):
        timings.verify_output_coverage(base, head)


def test_existing_owner_cannot_absorb_its_siblings_comparison(tmp_path):
    base, head = tmp_path / "base", tmp_path / "head"
    write_component(base, "original", "first")
    write_component(base, "sibling", "first")
    write_component(head, "sibling", "first")
    with pytest.raises(ValueError, match="original/probe.*removed expected outputs"):
        timings.verify_output_coverage(base, head)


@pytest.mark.parametrize("selection", [None, "original", "extracted"])
@pytest.mark.parametrize("slow", [False, True])
def test_moved_component_compares_the_original_and_extracted_binaries(
    tmp_path, monkeypatch, capsys, selection, slow
):
    base, head = tmp_path / "base", tmp_path / "head"
    old, new = [root / "projects/ryo" for root in (base, head)]
    write_component(old, "original", "old/one")
    moved = write_component(new, "extracted", "new/one")
    moved.write_text(moved.read_text() + "# extracted from original\n")
    # Both packages also have ordinary, same-owner work to price independently.
    for root in (old, new):
        write_component(root, "original", "local/one", "local")
        write_component(root, "extracted", "existing/one", "existing")

    def members(root):
        return {
            path.name: ({"name": path.name}, path)
            for path in sorted((root / "crates").iterdir())
        }

    monkeypatch.setattr(timings, "workspace_members", members)
    monkeypatch.setattr(timings, "reference_verifier", lambda _: stub_verifier)
    builds = Counter()

    def build(root, package, *_):
        binary = root / "crates" / package["name"]
        builds[binary] += 1
        return binary

    monkeypatch.setattr(timings, "build_binary", build)
    calls = Counter()

    def receipt(command, cwd, **kwargs):
        binary, _, operation, *_ = command
        assert binary == cwd
        calls[operation, binary] += 1
        (fixture,) = captures(cwd, operation)[operation].values()
        cost = (
            70_000
            if slow and cwd == new / "crates/extracted" and operation == "probe"
            else 50_000
        )
        rows = sample(fixture.digest, "one")
        for stage, value in [("present", "true"), ("calls", "1")]:
            rows.insert(
                4,
                f"CHECK\tPASS\tprobe\tpoint.index.run.{stage}\tcorpus=one sample=1 expected={value} observed={value}",
            )
        rows.append("POINT\tindex.run\tcalls=1\twall_ns=5\tthread_cpu_ns=4")
        return (
            finished(rows)
            .replace("\tprobe\t", f"\t{operation}\t")
            .replace("wall_ns=5", f"wall_ns={cost}")
        )

    monkeypatch.setattr("subprocess.check_output", receipt)
    status = timings.run(
        base, head, tmp_path, selection, "probe" if selection else None
    )
    assert status == int(slow)
    assert set(calls) == {
        ("probe", old / "crates/original"),
        ("probe", new / "crates/extracted"),
    } | (
        set()
        if selection
        else {
            (operation, root / "crates" / package)
            for operation, package in [("local", "original"), ("existing", "extracted")]
            for root in (old, new)
        }
    )
    assert set(builds.values()) == {1}
    if not selection and not slow:
        sibling = new / "crates/original/tests/fixtures/local/one/case.toml"
        sibling.write_text(
            sibling.read_text().replace('sha256 = "answer"', 'sha256 = "changed"')
        )
        assert timings.run(base, head, tmp_path, None, None) == 1
        assert "UNPRICED original/local" in capsys.readouterr().err
    if slow:
        error = capsys.readouterr().err
        assert "REGRESSION extracted/probe new/one/case.toml operation wall_ns" in error
        assert "point.index.run wall_ns" in error


def test_operation_count_change_breaks_an_otherwise_identical_move(tmp_path):
    for root, package, count in [("base", "original", 2), ("head", "extracted", 3)]:
        path = write_component(tmp_path / root, package, "one")
        path.write_text(
            path.read_text()
            .replace("probe = 1", f"probe = {count}")
            .replace("calls = 1", "calls = 2")
        )
    with pytest.raises(ValueError, match="removed expected outputs"):
        timings.verify_output_coverage(tmp_path / "base", tmp_path / "head")


@pytest.mark.parametrize("missing", ["original", "extracted"])
def test_unregistered_source_or_destination_cannot_skip_moved_work(
    tmp_path, missing, monkeypatch
):
    base, head = tmp_path / "base", tmp_path / "head"
    for root, name in [(base, "original"), (head, "extracted")]:
        write_component(root / "projects/ryo", name, "one")

    def members(root):
        return {
            path.name: ({"name": path.name}, path)
            for path in (root / "crates").iterdir()
            if path.name != missing
        }

    monkeypatch.setattr(timings, "workspace_members", members)
    with pytest.raises(ValueError, match=f"{missing}/probe: missing timing owner"):
        timings.run(base, head, tmp_path, "extracted", "probe")


def test_moved_workload_follows_logical_artifacts_even_when_storage_names_collide():
    native = replace(CAPTURE, workload="data.capture")
    literal = replace(CAPTURE, workload="data", stored_workload="data.capture")
    before = {"left": native, "right": literal}
    after = {"right": native, "left": literal}
    assert timings.common_captures(before, after, same_package=False) == {
        "left": "right",
        "right": "left",
    }


def test_workflow_answers_alone_cannot_establish_a_component_move(tmp_path):
    for root, package in [("base", "original"), ("head", "extracted")]:
        path = write_component(tmp_path / root, package, "one")
        path.write_text(path.read_text().partition("[components]")[0])
    with pytest.raises(ValueError, match="removed expected outputs"):
        timings.verify_output_coverage(tmp_path / "base", tmp_path / "head")


@pytest.fixture
def extended_capture(tmp_path):
    roots = [tmp_path / arm / "projects/ryo" for arm in ("base", "head")]
    paths = []
    for root in roots:
        path = write_component(root, "library", "corpus")
        content = "format = 1\n" + path.read_text()
        for file, data in [("input.bin", "payload"), ("answer.txt", "answer")]:
            (path.parent / file).write_text(data)
            content = content.replace(
                f'sha256 = "{data}"', f'sha256 = "{sha256(data.encode()).hexdigest()}"'
            )
        path.write_text(content)
        paths.append(path)
    current = paths[1]
    (current.parent / "width.txt").write_bytes(b"42")
    current.write_text(
        current.read_text()
        + f'''
[[files]]
path = "width.txt"
roles = ["expected"]
sha256 = "{sha256(b"42").hexdigest()}"
'''
    )
    return paths


def answer_pairs(paths, *, same_package=True):
    directories = tuple(path.parents[3] for path in paths)
    cases = [captures(directory)["probe"] for directory in directories]
    return timings.common_captures(
        *cases, same_package=same_package, directories=directories
    )


@pytest.mark.parametrize(
    ("old", "new"),
    [
        ('roles = ["expected"]', 'roles = ["input", "expected"]'),
        ('"src/index/service.rs"', '"src/other/service.rs"'),
        ('point = "index.run"', 'point = "other"'),
        ("counts = {}", "counts = { extra = 2 }"),
        ("counts = {}", 'counts = {}\n[entry_clocks]\nprobe = "index.run"'),
        ('["value"]', '["other"]'),
        ("calls = 1", "calls = 2"),
        ("probe = 1", "probe = 2"),
        ("format = 1", "format = 2"),
        ("format = 1", "format = true"),
        ('"width.txt"', '"alias/../width.txt"'),
        ('"width.txt"', '"./width.txt"'),
        ('"width.txt"', '"width.txt.capture"\nliteral_path = "width.txt"'),
        ('roles = ["input"]', 'roles = ["input", "expected"]'),
    ],
)
def test_additional_evidence_does_not_mask_other_changes(extended_capture, old, new):
    base, head = extended_capture
    if old == "probe = 1":
        for path in (base, head):
            path.write_text(path.read_text().replace("calls = 1", "calls = 2"))
    prefix, found, suffix = head.read_text().rpartition(old)
    assert found
    head.write_text(prefix + new + suffix)
    assert not answer_pairs(extended_capture)


@pytest.mark.parametrize(
    ("arm", "file"),
    [(0, "answer.txt"), (1, "answer.txt"), (1, "input.bin"), (1, "width.txt")],
)
def test_expected_additions_check_actual_bytes_in_both_arms(
    extended_capture, arm, file
):
    (extended_capture[arm].parent / file).write_bytes(b"stale digest")
    assert not answer_pairs(extended_capture)


@pytest.mark.parametrize("alias", ["symlink", "hardlink", "literal", "duplicate"])
def test_extra_artifact_must_have_its_own_name_and_storage(extended_capture, alias):
    _, head = extended_capture
    extra = head.parent / "width.txt"
    if alias in {"symlink", "hardlink"}:
        answer = head.parent / "answer.txt"
        extra.unlink()
        if alias == "symlink":
            extra.symlink_to(answer)
        else:
            extra.hardlink_to(answer)
        head.write_text(
            head.read_text().replace(
                sha256(b"42").hexdigest(), sha256(answer.read_bytes()).hexdigest()
            )
        )
        assert not answer_pairs(extended_capture)
    elif alias == "literal":
        for path in extended_capture:
            (path.parent / "answer.txt").rename(path.parent / "answer.txt.capture")
            path.write_text(
                path.read_text().replace(
                    'path = "answer.txt"',
                    'path = "answer.txt.capture"\nliteral_path = "answer.txt"',
                )
            )
        head.write_text(head.read_text().replace('"width.txt"', '"answer.txt"'))
        with pytest.raises(ValueError, match="ambiguous workload artifact"):
            answer_pairs(extended_capture)
    else:
        head.write_text(head.read_text().replace('"width.txt"', '"answer.txt"'))
        with pytest.raises(ValueError, match="ambiguous workload artifact"):
            answer_pairs(extended_capture)


def test_added_evidence_never_matches_a_move(extended_capture):
    assert not answer_pairs(extended_capture, same_package=False)
    _, head = extended_capture
    moved = head.parent.with_name("renamed")
    head.parent.rename(moved)
    assert not answer_pairs([extended_capture[0], moved / "case.toml"])


@pytest.mark.parametrize("case", ["stable", "slow", "missing_answer"])
def test_extended_answers_price_both_original_receipts(
    tmp_path, extended_capture, monkeypatch, case, capsys
):
    base, head = tmp_path / "base", tmp_path / "head"
    references = {
        path.parents[3]: sha256(path.read_bytes()).hexdigest()
        for path in extended_capture
    }
    monkeypatch.setattr(
        timings,
        "workspace_members",
        lambda root: {"library": ({"name": "library"}, root / "crates/library")},
    )
    monkeypatch.setattr(timings, "reference_verifier", lambda _: stub_verifier)
    monkeypatch.setattr(
        timings, "build_binary", lambda root, *_: root / "crates/library"
    )
    calls = Counter()
    slow = case == "slow"

    def receipt(command, cwd, **kwargs):
        assert command[0] == cwd
        calls[cwd] += 1
        missing = case == "missing_answer" and cwd.is_relative_to(head)
        rows = sample(references[cwd], "corpus", answer=not missing)
        for stage, value in [("present", "true"), ("calls", "1")]:
            rows.insert(
                4,
                f"CHECK\tPASS\tprobe\tpoint.index.run.{stage}\tcorpus=corpus sample=1 expected={value} observed={value}",
            )
        rows.append("POINT\tindex.run\tcalls=1\twall_ns=5\tthread_cpu_ns=4")
        price = 75_000 if slow and cwd.is_relative_to(head) else 50_000
        return finished(rows).replace("wall_ns=5", f"wall_ns={price}")

    monkeypatch.setattr("subprocess.check_output", receipt)
    if case == "missing_answer":
        with pytest.raises(ValueError, match="named output"):
            timings.run(base, head, tmp_path, "library", "probe")
        return
    assert timings.run(base, head, tmp_path, "library", "probe") == int(slow)
    assert calls == {
        directory: 1 + timings.PAIRS * (2 if slow else 1) for directory in references
    }
    if slow:
        errors = capsys.readouterr().err
        assert "REGRESSION library/probe corpus/case.toml operation wall_ns" in errors
        assert "point.index.run wall_ns" in errors


def test_added_answer_cannot_replace_an_old_pinned_answer(extended_capture):
    _, head = extended_capture
    answer = head.parent / "answer.txt"
    answer.write_bytes(b"changed")
    head.write_text(
        head.read_text().replace(
            sha256(b"answer").hexdigest(), sha256(answer.read_bytes()).hexdigest()
        )
    )
    assert not answer_pairs(extended_capture)


def test_added_answer_must_not_alias_another_fixture(extended_capture):
    _, head = extended_capture
    sibling = head.parent.with_name("sibling")
    sibling.mkdir()
    (sibling / "answer.txt").hardlink_to(head.parent / "width.txt")
    assert not answer_pairs(extended_capture)


def _git(repo, *args):
    import subprocess

    return subprocess.run(
        ["git", *args],
        cwd=repo,
        check=True,
        capture_output=True,
        text=True,
    )


def _init_timing_repo(tmp_path):
    repo = tmp_path / "repo"
    repo.mkdir()
    _git(repo, "init", "-q")
    _git(repo, "config", "user.email", "test@example.com")
    _git(repo, "config", "user.name", "Test")
    (repo / "README.md").write_text("base\n")
    (repo / "projects/ryo/crates/engine/src").mkdir(parents=True)
    (repo / "projects/ryo/crates/engine/src/lib.rs").write_text("pub fn a() {}\n")
    _git(repo, "add", ".")
    _git(repo, "commit", "-qm", "base")
    return repo


def test_timing_inputs_covers_every_ryo_workspace_member_and_path_dependency():
    repo = timings.REPO_ROOT
    ryo_root = repo / "projects/ryo"
    manifest = tomllib.loads((ryo_root / "Cargo.toml").read_text(encoding="utf-8"))
    members = [
        (ryo_root / member).resolve().relative_to(repo).as_posix()
        for member in manifest["workspace"]["members"]
    ]
    path_deps = []
    for member in members:
        pkg = tomllib.loads((repo / member / "Cargo.toml").read_text(encoding="utf-8"))
        for table in ("dependencies", "dev-dependencies", "build-dependencies"):
            for spec in pkg.get(table, {}).values():
                if isinstance(spec, dict) and "path" in spec:
                    dep = (repo / member / spec["path"]).resolve().relative_to(repo).as_posix()
                    path_deps.append(dep)
    covered = timings.TIMING_INPUTS
    for target in sorted(set(members + path_deps)):
        assert any(
            target == prefix or target.startswith(f"{prefix}/") for prefix in covered
        ), f"TIMING_INPUTS misses ryo workspace member or path dependency: {target}"


def test_has_timing_input_changes_in_real_git_repo(tmp_path):
    repo = _init_timing_repo(tmp_path)
    base = _git(repo, "rev-parse", "HEAD").stdout.strip()
    assert not timings.has_timing_input_changes(repo, base)

    # Unrelated commit still skips.
    (repo / "README.md").write_text("updated\n")
    _git(repo, "commit", "-qam", "docs")
    assert not timings.has_timing_input_changes(repo, base)

    # Unstaged edit to a ryo input triggers.
    lib = repo / "projects/ryo/crates/engine/src/lib.rs"
    lib.write_text("pub fn b() {}\n")
    assert timings.has_timing_input_changes(repo, base)

    # Staged edit triggers.
    _git(repo, "add", "projects/ryo/crates/engine/src/lib.rs")
    assert timings.has_timing_input_changes(repo, base)

    # Committed edit triggers.
    _git(repo, "commit", "-qm", "ryo edit")
    assert timings.has_timing_input_changes(repo, base)
    after_edit = _git(repo, "rev-parse", "HEAD").stdout.strip()
    assert not timings.has_timing_input_changes(repo, after_edit)

    # Untracked ancestor Cargo config triggers.
    (repo / "projects/.cargo").mkdir(parents=True)
    cfg = repo / "projects/.cargo/config.toml"
    cfg.write_text("[build]\n")
    assert timings.has_timing_input_changes(repo, after_edit)
    cfg.unlink()
    assert not timings.has_timing_input_changes(repo, after_edit)

    # Deletion of a tracked timing input triggers.
    lib.unlink()
    assert timings.has_timing_input_changes(repo, after_edit)
    _git(repo, "checkout", "--", "projects/ryo/crates/engine/src/lib.rs")

    # Rename out of ryo inputs triggers.
    _git(repo, "mv", "projects/ryo/crates/engine/src/lib.rs", "moved.rs")
    assert timings.has_timing_input_changes(repo, after_edit)

    # Invalid revision fails closed (raises CalledProcessError).
    import subprocess

    with pytest.raises(subprocess.CalledProcessError):
        timings.has_timing_input_changes(repo, "nonexistent-revision-xyz")


def test_main_skips_only_unfiltered_invocations_when_no_timing_inputs_changed(
    monkeypatch, capsys
):
    monkeypatch.setattr(sys, "argv", ["component_timings.py", "--base", "abc123"])
    monkeypatch.setattr(timings, "has_timing_input_changes", lambda root, rev: False)

    def fail_checkout(*args, **kwargs):
        raise AssertionError("checkout must not run when no timing inputs changed")

    monkeypatch.setattr(timings, "checkout", fail_checkout)
    assert timings.main() == 0
    assert "SKIP: no ryo component timing inputs changed since abc123." in capsys.readouterr().out

    # Explicit --package must NOT fast-skip (preserves selection validation & manual runs).
    called: list[str] = []

    class FakeCheckout:
        def __init__(self, root, rev):
            called.append(rev)

        def __enter__(self):
            return timings.REPO_ROOT

        def __exit__(self, *args):
            return False

    monkeypatch.setattr(
        sys, "argv", ["component_timings.py", "--base", "abc123", "--package", "missing"]
    )
    monkeypatch.setattr(timings, "checkout", FakeCheckout)
    monkeypatch.setattr(timings, "run", lambda *args: 42)
    assert timings.main() == 42
    assert called == ["abc123"]


@pytest.mark.parametrize("retained", ["directory", "relocated", "unregistered", None])
def test_only_a_completely_removed_workspace_member_retires(
    tmp_path, monkeypatch, retained
):
    base, head = tmp_path / "base", tmp_path / "head"
    write_component(base, "archive", "first", "compress")
    write_component(base, "archive", "second", "decode")
    original = "crates/storage/codec"
    (base / "crates/storage").mkdir()
    (base / "crates/archive").rename(base / original)
    for root in (base, head):
        write_component(root, "index", "lookup")
    if retained == "directory":
        (head / original).mkdir(parents=True)

    def metadata(command, cwd, **_):
        assert command[:2] == ["cargo", "metadata"]
        paths = {"index": "crates/index"}
        if cwd == base:
            paths["archive"] = original
        elif retained == "relocated":
            paths["archive"] = "tools/new-location"
        members = list(paths)
        if retained == "unregistered" and cwd == base:
            members.remove("archive")
        return json.dumps({
            "workspace_members": members,
            "packages": [
                {"id": name, "name": name, "manifest_path": str(cwd / path / "Cargo.toml")}
                for name, path in paths.items()
            ],
        })

    monkeypatch.setattr(timings.subprocess, "check_output", metadata)
    roots = (base, head)
    members = tuple(timings.workspace_members(root) for root in roots)
    retired = timings.retired_members(*roots, *members)
    if retained:
        assert not retired
        with pytest.raises(ValueError, match="archive/compress.*removed expected outputs"):
            timings.verify_output_coverage(*roots, retired)
        return

    assert retired == {"archive"}
    moves = timings.verify_output_coverage(*roots, retired)
    old, new = timings.paired_inventory(roots, members, None, None, moves, retired)
    assert old.keys() == new.keys() == {("index", "index")}
    (head / "crates/index/tests/fixtures/lookup/case.toml").unlink()
    with pytest.raises(ValueError, match="index/probe.*removed expected outputs"):
        timings.verify_output_coverage(*roots, retired)
