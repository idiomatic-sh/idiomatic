"""Controls for proof of shared test execution on each compiled implementation."""

import pytest

from ci.scripts.checks.port_contracts import placements, verify

EXPECTED = {("cache", "memory")}
OWNER = "outbound::cache::adapters::memory::adapter_test::succeeds"
CHECKER = "demo::outbound::cache::fixtures::contract"
SUBJECT = (
    "demo::outbound::cache::adapters::memory::adapter::CacheMemoryAdapter<demo::Kit>"
)


def output(owner=OWNER, checker=CHECKER, subject=SUBJECT):
    return f"CONTRACT\t{owner}\t{checker}\t{subject}\n"


PASSED = f"test {OWNER} ... ok"


def test_discovers_new_production_adapter_even_without_tests(tmp_path):
    directory = tmp_path / "src/outbound/cache/adapters"
    for name in ("memory", "disk"):
        (directory / name).mkdir(parents=True)
        (directory / name / "adapter.rs").touch()
    assert placements(tmp_path) == EXPECTED | {("cache", "disk")}
    with pytest.raises(ValueError, match="disk"):
        verify("demo", placements(tmp_path), PASSED, output())


def test_matches_opaque_concrete_generic_and_repeated_checks():
    verify("demo", EXPECTED, PASSED, output() + output())


@pytest.mark.parametrize(
    "text",
    [
        "",
        f"test {OWNER} ... ignored",
        f"test {OWNER} ... ok",
        output(owner=OWNER.replace("memory", "disk")),
        output(owner=OWNER.replace("cache", "load")),
        output(owner="outbound::cache::fixtures::fake::tests::succeeds"),
        output(checker=CHECKER.replace("cache", "load")),
        output(checker=CHECKER.replace("demo", "sibling")),
        output(subject=SUBJECT.replace("memory", "disk")),
        output(subject=SUBJECT.replace("demo", "sibling")),
        output(subject=SUBJECT.replace("CacheMemoryAdapter", "OtherAdapter")),
        output(subject=f"demo::Wrapper<{SUBJECT}>"),
        output(subject="demo::outbound::cache::fixtures::fake::Memory"),
        output(owner="other::succeeds"),
        f"CONTRACT\t{OWNER}\t{CHECKER}\n",
    ],
)
def test_rejects_missing_disabled_misrouted_or_incomplete_evidence(text):
    with pytest.raises(ValueError):
        verify("demo", EXPECTED, PASSED, text)


@pytest.mark.parametrize("status", ["ignored", "FAILED", "filtered out"])
def test_receipt_requires_passing_test(status):
    with pytest.raises(ValueError, match="passing test"):
        verify("demo", EXPECTED, f"test {OWNER} ... {status}", output())


def test_fake_and_adapter_require_independent_subjects(tmp_path):
    port = tmp_path / "src/outbound/cache"
    adapter = port / "adapters/memory"
    adapter.mkdir(parents=True)
    (adapter / "adapter.rs").touch()
    (port / "fixtures").mkdir()
    (port / "fixtures/fake.rs").touch()
    expected = placements(tmp_path)
    assert expected == EXPECTED | {("cache", None)}
    fake = "outbound::cache::fixtures::fake::tests::succeeds"
    subject = "demo::outbound::cache::fixtures::fake::CacheFake"
    passed = f"{PASSED}\ntest {fake} ... ok"
    evidence = output(owner=fake, subject=subject)
    verify("demo", expected, passed, output() + evidence)
    with pytest.raises(ValueError, match="fixtures/fake"):
        verify("demo", expected, passed, output())
    with pytest.raises(ValueError, match="adapters/memory"):
        verify("demo", expected, passed, evidence)
    with pytest.raises(ValueError, match="passing test"):
        verify("demo", expected, PASSED, output() + evidence)
    for wrong in (
        output(owner=fake),
        output(owner=fake, subject=subject.replace("CacheFake", "StandIn")),
        output(owner=fake, subject=subject, checker=CHECKER.replace("cache", "load")),
        output(subject=subject),
    ):
        with pytest.raises(ValueError, match="unexpected"):
            verify("demo", expected, passed, output() + evidence + wrong)
