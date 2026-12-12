from collections import Counter

import pytest

from ci.scripts.checks.component_replays import verify_report


def sample(digest, name, answer=True):
    prefix = "CHECK\tPASS\tprobe\t"
    rows = [prefix + f"capture\tcase corpus={name} digest={digest}"]
    if answer:
        rows.append(prefix + f"oracle.value\tcorpus={name} sample=1 matched")
    rows += [
        prefix + f"component-entry\tcorpus={name} sample=1 matched",
        f"REPLAY\tprobe\tsample=1\tcorpus={name}\tcapture={digest}\twall_ns=5\tthread_cpu_ns=4",
    ]
    return rows


def finished(rows):
    checks = sum(line.startswith("CHECK\t") for line in rows)
    return "\n".join([*rows, f"CHECK-SUMMARY\tpassed={checks}\tfailed=0"])


def test_each_capture_must_verify_its_own_answer():
    a, b = "a" * 64, "b" * 64
    expected = Counter([a, b])
    verify_report("probe", expected, finished(sample(a, "first") + sample(b, "second")))
    with pytest.raises(ValueError, match="answer"):
        verify_report(
            "probe", expected, finished(sample(a, "first") + sample(b, "second", False))
        )


def test_ignored_finish_and_failed_verifier_cannot_pass():
    digest = "a" * 64
    rows = sample(digest, "first")
    with pytest.raises(ValueError, match="summary"):
        verify_report("probe", Counter([digest]), "\n".join(rows))
    rows.insert(1, "CHECK\tFAIL\tprobe\toracle\tcorpus=first sample=1 no verifier")
    with pytest.raises(ValueError, match="failed"):
        verify_report("probe", Counter([digest]), "\n".join(rows))


def test_single_call_uses_the_production_clocks():
    digest = "a" * 64
    rows = sample(digest, "worker")
    rows.append("POINT\tworker.fill\tcalls=1\twall_ns=5\tthread_cpu_ns=4")
    verify_report("probe", Counter([digest]), finished(rows), {digest: "worker.fill"})
    rows[-2] = rows[-2].replace("wall_ns=5", "wall_ns=500")
    with pytest.raises(ValueError, match="did not time"):
        verify_report(
            "probe", Counter([digest]), finished(rows), {digest: "worker.fill"}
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
            Counter([digest]),
            finished(rows),
            {digest: "outer"},
            required_enclosures={digest},
        )

    with pytest.raises(ValueError, match="enclosing span"):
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
        'files = []\n[operations]\nprobe = 1\nowned = 2\n[components]\nowned = "src/run/service.rs"\n'
    )
    second.write_text("[operations]\nprobe = 3\n")
    expected = Counter(sha256(p.read_bytes()).hexdigest() for p in [first, second])
    assert inventory(tmp_path)[1] == {"probe": expected}
    assert inventory(tmp_path, "owned")[1] == {}
    assert inventory(tmp_path, "probe")[1] == {"probe": expected}

    second.write_text("[operations]\nowned = 3\n")
    with pytest.raises(ValueError, match="inconsistent"):
        inventory(tmp_path)


def test_workflow_replay_must_check_each_answer_and_cannot_replace_component():
    from ci.scripts.checks.component_replays import verify_workflow

    a, b = "a" * 64, "b" * 64
    expected = Counter([a, b])

    def workflow(rows):
        return finished([line for line in rows if "component-entry" not in line])

    valid = workflow(sample(a, "first") + sample(b, "second"))
    verify_workflow("probe", expected, valid)
    with pytest.raises(ValueError, match="entry"):
        verify_report("probe", expected, valid)
    with pytest.raises(ValueError, match="answer"):
        verify_workflow(
            "probe", expected, workflow(sample(a, "first") + sample(b, "second", False))
        )
    with pytest.raises(ValueError, match="expected"):
        verify_workflow("probe", expected, workflow(sample(a, "first")))
