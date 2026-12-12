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
    return f"test {owner} ... ok\n---- {owner} stdout ----\nCONTRACT\t{checker}\t{subject}\n"


def test_discovers_new_production_adapter_even_without_tests(tmp_path):
    directory = tmp_path / "src/outbound/cache/adapters"
    for name in ("memory", "disk"):
        (directory / name).mkdir(parents=True)
        (directory / name / "adapter.rs").touch()
    assert placements(tmp_path) == EXPECTED | {("cache", "disk")}
    with pytest.raises(ValueError, match="disk"):
        verify("demo", placements(tmp_path), output())


def test_matches_opaque_concrete_generic_and_repeated_checks():
    verify("demo", EXPECTED, output() + output())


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
        output().replace("... ok", "... ignored"),
        output().replace("... ok", "... FAILED"),
        output(subject=f"demo::Wrapper<{SUBJECT}>"),
        output(subject="demo::outbound::cache::fixtures::fake::Memory"),
        f"---- {OWNER} stdout ----\n" + output(owner="other::succeeds"),
        f"---- {OWNER} stdout ----\nCONTRACT\t{CHECKER}\n",
    ],
)
def test_rejects_missing_disabled_misrouted_or_incomplete_evidence(text):
    with pytest.raises(ValueError):
        verify("demo", EXPECTED, text)
