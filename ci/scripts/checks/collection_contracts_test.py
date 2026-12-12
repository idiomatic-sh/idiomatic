"""Failures that static checker discovery alone cannot catch."""

import pytest

from ci.scripts.checks.collection_contracts import Contract, placements, verify

BASE = "catalog::collections::operators"
TEST = f"{BASE}::group_min::item_test::shared"
SUBJECT = f"demo::{BASE}::group_min::item::GroupMin"
CHECKER = "demo::cases::exercise"
EXPECTED = {TEST: Contract("cases::exercise", f"{BASE}::group_min::item")}
PASSED = f"test {TEST} ... ok"
SPEC = {
    "spec": "idiomatic.ryo/collection-contracts",
    "include": ["crates/demo/src/catalog/collections/operators"],
    "params": {"checker": "crate::cases::exercise", "entry": "shared"},
}


def receipt(test=TEST, checker=CHECKER, subject=SUBJECT):
    return f"CONTRACT\t{test}\t{checker}<{subject}>\t{subject}\n"


def test_new_item_requires_its_own_receipt_without_declaring_a_test(tmp_path):
    directory = tmp_path / "crates/demo"
    root = tmp_path / SPEC["include"][0]
    member = root / "group_min"
    member.mkdir(parents=True)
    (member / "item.rs").touch()
    assert placements(tmp_path, [directory], [SPEC]) == {directory: EXPECTED}
    verify("demo", EXPECTED, PASSED, receipt())
    (root / "group_max").mkdir()
    (root / "group_max/item.rs").touch()
    expected = placements(tmp_path, [directory], [SPEC])[directory]
    with pytest.raises(ValueError, match="group_max"):
        verify("demo", expected, PASSED, receipt())


def test_unknown_empty_unowned_and_repeated_collections_fail(tmp_path):
    directory = tmp_path / "crates/demo"
    root = tmp_path / SPEC["include"][0]
    with pytest.raises(ValueError, match="unknown"):
        placements(tmp_path, [directory], [SPEC])
    root.mkdir(parents=True)
    with pytest.raises(ValueError, match="empty"):
        placements(tmp_path, [directory], [SPEC])
    with pytest.raises(ValueError, match="outside"):
        placements(tmp_path, [], [SPEC])
    (root / "group_min").mkdir()
    (root / "group_min/item.rs").touch()
    with pytest.raises(ValueError, match="duplicate"):
        placements(tmp_path, [directory], [SPEC, SPEC])


@pytest.mark.parametrize(
    "evidence",
    [
        "",
        "CONTRACT\tmissing-fields",
        receipt() + receipt(),
        receipt(test=TEST.replace("group_min", "group_max")),
        receipt(test=TEST.replace("shared", "private")),
        receipt(checker=CHECKER.replace("exercise", "noop")),
        receipt(checker=CHECKER.replace("demo", "other")),
        receipt(
            subject=SUBJECT.replace("group_min", "group_max").replace(
                "GroupMin", "GroupMax"
            )
        ),
        receipt(subject=SUBJECT.replace("demo", "other")),
        receipt(subject=SUBJECT.replace("::item::", "::item_test::")),
        receipt(subject=f"demo::Wrapper<{SUBJECT}>"),
        receipt().replace("GroupMin>", "GroupMax>"),
    ],
)
def test_missing_swapped_duplicate_and_untyped_evidence_fails(evidence):
    with pytest.raises(ValueError):
        verify("demo", EXPECTED, PASSED, evidence)


@pytest.mark.parametrize("status", ["ignored", "FAILED", "filtered out"])
def test_the_owner_must_pass(status):
    with pytest.raises(ValueError, match="passing"):
        verify("demo", EXPECTED, PASSED.replace("ok", status), receipt())


def test_surviving_collection_cannot_lose_its_spec(tmp_path):
    directory = tmp_path / "crates/demo"
    first = SPEC["include"][0]
    second = first.replace("operators", "functions")
    both = dict(SPEC, include=[first, second])
    for path in (first, second):
        root = tmp_path / path / "group_min"
        root.mkdir(parents=True)
        (root / "item.rs").touch()
    with pytest.raises(ValueError, match="functions"):
        placements(tmp_path, [directory], [SPEC], [both])
    wildcard = dict(SPEC, include=[first.replace("operators", "*")])
    assert len(placements(tmp_path, [directory], [wildcard], [both])[directory]) == 2
    with pytest.raises(ValueError, match="functions"):
        placements(tmp_path, [directory], [SPEC], [wildcard])
    (tmp_path / second / "group_min/item.rs").unlink()
    assert placements(tmp_path, [directory], [SPEC], [both]) == {directory: EXPECTED}


def test_adapter_receipts_follow_production_paths_and_surviving_base_scope(tmp_path):
    directory = tmp_path / "crates/demo"
    spec = dict(SPEC, include=["crates/demo/src/output/render/adapters"])
    root = tmp_path / spec["include"][0]
    member = root / "text"
    member.mkdir(parents=True)
    (member / "adapter.rs").touch()
    module = "output::render::adapters::text"
    test = f"{module}::adapter_test::shared"
    subject = f"demo::{module}::adapter::TextRender<instrumentation::Recorder>"
    passed = f"test {test} ... ok"
    expected = placements(tmp_path, [directory], [spec])[directory]
    assert expected == {test: Contract("cases::exercise", f"{module}::adapter")}
    evidence = receipt(test=test, subject=subject)
    verify("demo", expected, passed, evidence)
    for wrong in (
        evidence.replace("::text::adapter::", "::other::adapter::"),
        evidence.replace("::adapter::", "::adapter_test::"),
        evidence.replace("::Recorder>", "::Recorder>::Other"),
        evidence.replace("::Recorder>", "::Off>", 1),
        evidence.replace("::adapter_test::", "::item_test::"),
    ):
        with pytest.raises(ValueError):
            verify("demo", expected, passed, wrong)
    with pytest.raises(ValueError, match="text/adapter.rs"):
        placements(tmp_path, [directory], [], [spec])
    (root / "extra").mkdir()
    (root / "extra/adapter.rs").touch()
    with pytest.raises(ValueError, match="extra"):
        verify(
            "demo",
            placements(tmp_path, [directory], [spec])[directory],
            passed,
            evidence,
        )
