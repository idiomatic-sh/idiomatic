from __future__ import annotations

from ..domain.types import ChangedPath, DiffRange
from .contract import BASE, HEAD, assert_contract
from .fake import FakeDiff


def test_contract() -> None:
    assert_contract(FakeDiff({"before": BASE, "after": HEAD}))


def test_snapshots_are_independent_of_later_edits() -> None:
    files = {"one": b""}
    port = FakeDiff({"a": {}, "b": files})
    files.clear()
    assert port.diff(DiffRange("a", "b")).paths == (ChangedPath("one"),)
